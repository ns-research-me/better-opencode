#!/usr/bin/env node
/* Regenerate docs/screenshots/agent-create.png
 * from REAL `boc` output against a throwaway
 * fixture (HOME/XDG in a temp dir; the
 * developer's real config is never read or
 * written). Round 357: `boc agents create`
 * (OpenCode `agent create`, non-interactive)
 * previews with --dry-run writing nothing, then
 * creates .opencode/agents/reviewer.md with
 * read+grep allowed and everything omitted
 * denied, `boc agents show` reads it back, and
 * a second create refuses instead of
 * overwriting. Assertions run before anything
 * renders.
 * Usage: node scripts/screenshot-agent-create.mjs */
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
if (!existsSync(boc)) {
  const cargo = join(homedir(), ".cargo", "bin", "cargo");
  execFileSync(existsSync(cargo) ? cargo : "cargo", ["build", "-p", "boc-cli"],
    { cwd: root, stdio: "inherit" });
}

const fixture = mkdtempSync(join(tmpdir(), "boc-agent-create-shot-"));
const repo = join(fixture, "project");
mkdirSync(repo, { recursive: true });
const env = { ...process.env, HOME: fixture, XDG_CONFIG_HOME: join(fixture, "config") };
delete env.OPENCODE_CONFIG; delete env.OPENCODE_CONFIG_DIR;

const createArgs = ["agents", "create", "reviewer", "--path", ".opencode",
  "--description", "Reviews code for bugs", "--mode", "subagent",
  "--permissions", "read,grep"];
const run = (argv) => execFileSync(boc, argv,
  { env, encoding: "utf8", cwd: repo, timeout: 60000 });

const dryRun = run([...createArgs, "--dry-run"]);
const dryRunWroteNothing = !existsSync(join(repo, ".opencode"));
const created = run(createArgs);
const fileText = readFileSync(join(repo, ".opencode", "agents", "reviewer.md"), "utf8");
const show = run(["agents", "show", "reviewer"]);
const again = spawnSync(boc, createArgs, { env, encoding: "utf8", cwd: repo, timeout: 60000 });

const shown = [
  "$ boc agents create reviewer --path .opencode --description \"Reviews code for bugs\" \\",
  "    --mode subagent --permissions read,grep --dry-run",
  dryRun.trimEnd(),
  "",
  "$ boc agents create reviewer --path .opencode --description \"Reviews code for bugs\" \\",
  "    --mode subagent --permissions read,grep",
  created.trimEnd(),
  "",
  "$ boc agents show reviewer",
  show.trimEnd(),
  "",
  "$ boc agents create reviewer ...   # again: refuses, never overwrites",
  (again.stderr || "").trim(),
].join("\n").split(fixture).join("<fixture>");

const problems = [];
const expect = (cond, label) => { if (!cond) problems.push(label); };
expect(dryRunWroteNothing, "dry run wrote nothing, not even directories");
expect(shown.includes("would create agent reviewer (subagent) at .opencode/agents/reviewer.md"),
  "dry run previews the target");
expect(shown.includes("created agent reviewer (subagent) at .opencode/agents/reviewer.md"),
  "create reports the file");
expect(shown.includes("permissions allowed: read, grep; denied: bash, edit, glob"),
  "allowed/denied named");
expect(shown.includes("glob/grep are one search family here"),
  "search-family expansion named");
expect(shown.includes("generated from the description; no model contacted"),
  "no model-generated prompt claimed");
expect(fileText.includes("  bash: deny") && fileText.includes("  read: allow")
  && fileText.includes("  mcp__*: deny"),
  "generated frontmatter denies omitted tools incl. MCP");
expect(shown.includes("reviewer (subagent, project (.opencode))"),
  "show reads the created agent back");
expect(again.status !== 0 && shown.includes("already exists; create never overwrites"),
  "second create refuses");
expect(!shown.includes(fixture), "fixture path never echoed");
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  console.error(shown);
  process.exit(1);
}

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:14px/1.5 ui-monospace,Menlo,Consolas,monospace}
main{padding:26px 32px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 14px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>agents create — non-interactive, omitted permissions denied</h1>
<p>Real CLI output against a throwaway fixture (round 357): boc agents create (OpenCode agent create; boc agent is an alias) previews with --dry-run writing nothing, then creates .opencode/agents/reviewer.md with read and grep allowed and everything omitted denied in the generated frontmatter, MCP tools included. Edit also covers write, lsp also covers diagnostics, and glob/grep are one search family here — each named in the output. Create-new only: a second create refuses instead of overwriting, and built-in names refuse. No wizard and no model-generated prompt: without --prompt the body restates the description, and no model was contacted.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "agent-create.html");
writeFileSync(page, html);

const playwrightShells = (() => {
  try {
    const base = join(homedir(), ".cache", "ms-playwright");
    return readdirSync(join(homedir(), ".cache", "ms-playwright"))
      .filter((d) => d.startsWith("chromium_headless_shell"))
      .map((d) => join(base, d, "chrome-headless-shell-linux64", "chrome-headless-shell"));
  } catch { return []; }
})();
const chrome = [process.env.CHROME_BIN, ...playwrightShells,
  "google-chrome", "chromium", "chromium-browser"]
  .filter(Boolean)
  .find((c) => (c.includes("/") ? existsSync(c) : true));
if (!chrome) { console.error("no Chromium binary found (set CHROME_BIN)"); process.exit(2); }

const out = join(root, "docs", "screenshots", "agent-create.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"),
  "--window-size=1280,1550",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/agent-create.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
