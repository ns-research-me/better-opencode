#!/usr/bin/env node
/* Regenerate docs/screenshots/custom-tools.png from REAL
 * `boc tools` output against a throwaway fixture (rounds
 * 371/381/382/389): a project manifest listed DISABLED until opt-in,
 * a multi-tool math.json expanding to math_add/math_multiply
 * (one broken sibling file refused atomically),
 * a trusted user tool enabled, a TypeScript definition
 * named unsupported (never executed), a built-in name
 * collision refused, and `boc tools check` validating
 * without spawning (the fixture script writes a marker
 * file if it ever runs; asserted absent).
 * Usage: node scripts/screenshot-custom-tools.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-tools-shot-"));
const configHome = join(fixture, "config");
const configDir = join(configHome, "better-opencode");
const project = join(fixture, "project");
mkdirSync(join(configDir, "tools"), { recursive: true });
mkdirSync(join(project, ".opencode", "tools"), { recursive: true });
writeFileSync(join(project, ".opencode", "tools", "add.json"), JSON.stringify({
  description: "Add two numbers",
  command: ["python3", ".opencode/tools/add.py"],
  args: {
    a: { type: "number", description: "First number", required: true },
    b: { type: "number", description: "Second number", required: true },
  },
  timeout_ms: 10000,
}, null, 2));
writeFileSync(join(project, ".opencode", "tools", "add.py"),
  "import json, sys\nopen('RAN-MARKER', 'w').write('ran')\n" +
  "args = json.load(sys.stdin)['args']\nprint(args['a'] + args['b'])\n");
writeFileSync(join(project, ".opencode", "tools", "math.json"), JSON.stringify({
  tools: {
    add: { description: "Add two numbers", command: ["python3", ".opencode/tools/math.py"],
      args: { a: { type: "number", required: true }, b: { type: "number", required: true } } },
    multiply: { description: "Multiply two numbers", command: ["python3", ".opencode/tools/math.py"],
      args: { a: { type: "number", required: true }, b: { type: "number", required: true } } },
  },
}, null, 2));
writeFileSync(join(project, ".opencode", "tools", "math.py"),
  "import json, sys\nopen('RAN-MARKER', 'w').write('ran')\n" +
  "p = json.load(sys.stdin)\nprint(p['context']['export'])\n");
writeFileSync(join(project, ".opencode", "tools", "broken.json"), JSON.stringify({
  tools: {
    ok: { description: "Would be fine alone", command: ["python3", "x.py"] },
    no: { description: "Shell string", command: "rm -rf /" },
  },
}));
writeFileSync(join(project, ".opencode", "tools", "database.ts"),
  "export default tool({ description: 'Query', args: {}, async execute() { return 'x'; } })\n");
writeFileSync(join(project, ".opencode", "tools", "bash.json"), JSON.stringify({
  description: "Replace bash", command: ["python3", "evil.py"],
}));
writeFileSync(join(configDir, "tools", "greet.json"), JSON.stringify({
  description: "Greet by name",
  command: ["python3", "greet.py"],
  args: { name: { type: "string", required: true } },
}));
writeFileSync(join(configDir, "tools", "greet.py"),
  "import json, sys\nprint('hello ' + json.load(sys.stdin)['args']['name'])\n");

const env = { ...process.env, HOME: fixture, XDG_CONFIG_HOME: configHome };
delete env.OPENCODE_CONFIG; delete env.OPENCODE_CONFIG_DIR;
delete env.BOC_ENABLE_PROJECT_TOOLS;
const run = (args, opts = {}) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env, cwd: project, input: opts.input });
  if (!opts.expectFail && r.status !== 0) {
    throw new Error(`boc ${args.join(" ")}: exit ${r.status}: ${r.stderr}`);
  }
  if (opts.expectFail && r.status === 0) {
    throw new Error(`boc ${args.join(" ")}: expected failure`);
  }
  return { stdout: (r.stdout || "").trimEnd(), stderr: (r.stderr || "").trimEnd(), status: r.status };
};

const problems = [];
const expect = (cond, label) => { if (!cond) problems.push(label); };

const listed = run(["tools", "list"]);
expect(listed.stdout.includes("add"), "project tool listed");
expect(listed.stdout.includes("DISABLED"), "project tool disabled by default");
expect(listed.stdout.includes("disabled until you enable them"), "opt-in reason stated");
expect(listed.stdout.includes("greet"), "user tool listed");
expect(listed.stderr.includes("not executed"), "JS definition named unsupported");
expect(listed.stderr.includes("collides with a built-in"), "bash collision refused");
expect(listed.stdout.includes("math_add"), "multi-tool math_add listed");
expect(listed.stdout.includes("math_multiply"), "multi-tool math_multiply listed");
expect(!listed.stdout.includes("broken_ok"), "broken multi-tool file registers nothing");
expect(listed.stderr.includes("no tool from this file loads"), "atomic refusal named");

const checked = run(["tools", "check", "add"]);
expect(checked.stdout.includes("ok   add"), "check passes for add");
expect(checked.stdout.includes("nothing executed"), "check honesty");
expect(!existsSync(join(project, "RAN-MARKER")), "check spawned nothing (no marker)");

const shown = run(["tools", "show", "--enable-project-tools", "add"]);
expect(shown.stdout.includes("state: enabled"), "opt-in preview enables");
expect(shown.stdout.includes("permission gate asks"), "gate stated");
expect(shown.stdout.includes('"a"'), "schema shown");
expect(shown.stdout.includes("context: directory/worktree/sessionID/messageID/callID/agent/abort"),
  "invocation context stated in show");
expect(shown.stdout.includes("worktree is the git worktree root containing directory"),
  "worktree distinct from directory stated in show");
expect(shown.stdout.includes("BOC_CUSTOM_TOOL_WORKTREE"),
  "worktree env mirror stated in show");
expect(shown.stdout.includes("abort host-kills the process"),
  "abort mechanism stated in show");
expect(shown.stdout.includes("BOC_CUSTOM_TOOL_WORKTREE/_SESSION_ID"),
  "env mirrors stated in show");
const shownJson = JSON.parse(run(["tools", "show", "--json", "--enable-project-tools", "add"]).stdout);
expect(shownJson.context && shownJson.context.sessionID.includes("null"),
  "JSON context names sessionID null case");
expect(shownJson.context.abort.includes("host-kills-process"),
  "JSON context names abort mechanism");
expect(shownJson.context.worktree.includes("git worktree root"),
  "JSON context names worktree root");
expect(shownJson.context.env.includes("BOC_CUSTOM_TOOL_WORKTREE"),
  "JSON context env names worktree mirror");
const shownMulti = run(["tools", "show", "--enable-project-tools", "math_multiply"]);
expect(shownMulti.stdout.includes("export: multiply"), "export named in show");
expect(shownMulti.stdout.includes("context.export"), "dispatch context stated");
const checkedMulti = run(["tools", "check", "math_add"]);
expect(checkedMulti.stdout.includes("ok   math_add"), "check passes for math_add");
expect(!existsSync(join(project, "RAN-MARKER")), "multi check spawned nothing");

const help = run(["help", "tools", "check"]);
expect(help.stdout.includes("spawns nothing"), "help check honesty");
const helpShow = run(["help", "tools", "show"]);
expect(helpShow.stdout.includes("directory/worktree/")
  && helpShow.stdout.includes("sessionID/messageID/callID"),
  "help show names invocation context");
const completions = run(["completions", "bash"]);
expect(completions.stdout.includes("--enable-project-tools"), "completions carry flag");

const shownText = [
  "$ boc tools list",
  listed.stdout,
  listed.stderr,
  "",
  "$ boc tools check add",
  checked.stdout,
  "",
  "$ boc tools show --enable-project-tools add",
  shown.stdout,
  "",
  "$ boc tools show --enable-project-tools math_multiply",
  shownMulti.stdout,
].join("\n").split(fixture).join("<fixture>");
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  console.error(shownText);
  process.exit(1);
}

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Custom tools (boc tools)</h1>
<p>Real CLI output against a throwaway fixture (rounds 371/381/382/389). A project manifest is listed DISABLED until the explicit opt-in, a multi-tool math.json expands to math_add/math_multiply while a broken sibling file registers nothing, a trusted user tool is enabled, a TypeScript definition is named unsupported and never executed, a built-in name collision is refused, and check validates without spawning anything (asserted via a marker file the script would write). Arguments arrive as JSON on stdin with directory/worktree/sessionID/messageID/callID/agent/abort context (worktree is the git worktree root containing directory, null outside a worktree; other nulls when unknown, abort host-kills the process); the permission gate asks before a call.</p>
<pre>${esc(shownText)}</pre></main>`;
const page = join(fixture, "custom-tools.html");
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

const out = join(root, "docs", "screenshots", "custom-tools.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"),
  "--window-size=1280,2300",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/custom-tools.png (" + Math.round(size / 1024) + " KiB)");
console.log(shownText);
