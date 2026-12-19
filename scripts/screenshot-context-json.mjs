#!/usr/bin/env node
/* Regenerate docs/screenshots/context-json.png from REAL
 * `boc memory|commands|instructions|skills|hooks` output.
 * Round 42: all five project-context commands silently
 * ignored unrecognised arguments — `boc memory bogus`,
 * `boc commands --json`, `boc skills bogus` and
 * `boc hooks anything` printed the human list, extra
 * arguments after `skills show <name> <resource>` were
 * dropped, and `boc memory add --json <note>` saved the
 * literal text "--json" into memory. Now each speaks
 * --json (list JSON is an index without bodies; show/search/
 * expand/add report content/outcome; load errors travel in
 * the payload), unknown subcommands/flags/extras are refused
 * by name, and a refused `memory add` writes nothing
 * (asserted). Everything runs against a throwaway fixture
 * project + config.
 * Usage: node scripts/screenshot-context-json.mjs */
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
if (!existsSync(boc)) {
  execFileSync("cargo", ["build", "-p", "boc-cli"], { cwd: root, stdio: "inherit" });
}
const fixture = mkdtempSync(join(tmpdir(), "boc-context-shot-"));
const project = join(fixture, "project");
const configHome = join(fixture, "config");
const write = (rel, text) => {
  const path = join(project, rel);
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, text);
};
write("AGENTS.md", "# Fixture project\n\n- Run the tests before saying done.\n");
write(".boc/memory/MEMORY.md", "- Deploy freeze on Fridays\n- Likes tea\n");
write(".boc/commands/review.md",
  "---\ndescription: Review a file for bugs (read-only)\nargument-hint: \"[path]\"\nmode: plan\n---\nReview @$1 for correctness bugs. Extra context: $ARGUMENTS\n");
write(".boc/skills/review/SKILL.md",
  "---\nname: review\ndescription: Review code for bugs and missing tests.\n---\n\n# Review\n\nReport findings by severity.\n");
write(".boc/skills/review/references/checklist.md", "# Checklist\n\n- Tests cover new behaviour.\n");
write(".boc/hooks.json", JSON.stringify({
  hooks: { PostToolUse: [{ matcher: "edit_file", command: "cargo fmt" }] },
}, null, 2));
const env = { ...process.env, XDG_CONFIG_HOME: configHome };
delete env.BOC_ENABLE_PROJECT_HOOKS;
const run = (args, cwd = project) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env, cwd });
  if (r.status !== 0) throw new Error(`boc ${args.join(" ")} failed: ${r.stderr}`);
  return (r.stderr + r.stdout).trimEnd();
};
const runFail = (args) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env, cwd: project });
  if (r.status === 0) throw new Error(`boc ${args.join(" ")} unexpectedly succeeded`);
  return (r.stderr + r.stdout).trimEnd();
};
const excerpt = (json, n) => json.split("\n").slice(0, n).join("\n") + "\n  …";

const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");
const instructionsJson = run(["instructions", "--json"]);
show("boc instructions --json   # index only, no bodies", instructionsJson);
const searchJson = run(["memory", "search", "deploy", "--json"]);
show("boc memory search deploy --json", searchJson);
const expandJson = run(["commands", "expand", "--json", "/review", "src/main.rs"]);
show("boc commands expand --json /review src/main.rs", expandJson);
const skillsJson = run(["skills", "--json"]);
show("boc skills --json   # first lines (full shape asserted)", excerpt(skillsJson, 18));
const hooksJson = run(["hooks", "--json"]);
show("boc hooks --json   # project hook disabled until opt-in", hooksJson);
const badSub = runFail(["memory", "bogus"]);
show("boc memory bogus   # refused, not the list", badSub);
const memoryPath = join(project, ".boc", "memory", "MEMORY.md");
const memoryBefore = readFileSync(memoryPath, "utf8");
const badAdd = runFail(["memory", "add", "--bogus", "should", "not", "save"]);
show("boc memory add --bogus should not save   # refused, nothing written", badAdd);
const memoryAfterRefusal = readFileSync(memoryPath, "utf8");
const addJson = run(["memory", "add", "--json", "Prefers", "small", "diffs"]);
show("boc memory add --json Prefers small diffs   # flag is not note text", addJson);
const badShow = runFail(["skills", "show", "review", "--json"]);
show("boc skills show review --json   # refused: --json goes before the name", badShow);

const problems = [];
const instructions = JSON.parse(instructionsJson);
if (instructions.count !== 1 || instructions.files[0].scope !== "project") problems.push("instructions shape");
if ("content" in instructions.files[0]) problems.push("instructions list leaks body");
if (!Array.isArray(instructions.errors)) problems.push("instructions errors");
const search = JSON.parse(searchJson);
if (search.count !== 1 || !search.hits[0].includes("Deploy freeze")) problems.push("memory search");
if (search.limit !== 50) problems.push("memory search default limit");
const limited = JSON.parse(run(["memory", "search", "--limit", "1", "s", "--json"]));
if (limited.count !== 1 || limited.limit !== 1) problems.push("memory search limit");
const expanded = JSON.parse(expandJson);
if (expanded.name !== "review" || expanded.mode !== "plan") problems.push("expand shape");
if (!expanded.prompt.includes("src/main.rs")) problems.push("expand prompt");
// A command argument may itself be --json (only the leading
// flag is boc's).
const literalArg = JSON.parse(run(["commands", "expand", "--json", "/review", "--json"]));
if (!literalArg.prompt.includes("--json")) problems.push("expand literal --json arg");
const commands = JSON.parse(run(["commands", "--json"]));
if (commands.count !== 1 || commands.commands[0].source !== "project") problems.push("commands shape");
if ("body" in commands.commands[0]) problems.push("commands list leaks body");
const skills = JSON.parse(skillsJson);
if (skills.count !== 1 || skills.skills[0].name !== "review") problems.push("skills shape");
if (!skills.skills[0].resources.includes("references/checklist.md")) problems.push("skill resources");
const skillShow = JSON.parse(run(["skills", "show", "--json", "review", "references/checklist.md"]));
if (skillShow.resource !== "references/checklist.md" || !skillShow.content.includes("Checklist")) {
  problems.push("skill show resource json");
}
const hooks = JSON.parse(hooksJson);
if (hooks.count !== 1 || hooks.enabled_count !== 0 || hooks.disabled_count !== 1) problems.push("hooks counts");
if (hooks.project_hooks_enabled !== false || hooks.hooks[0].enabled !== false) problems.push("project hook disabled");
if (!hooks.hooks[0].disabled_reason) problems.push("disabled reason present");
const added = JSON.parse(addJson);
if (added.added !== true || added.note !== "Prefers small diffs" || added.scope !== "project") problems.push("memory add json");
if (readFileSync(memoryPath, "utf8").includes("--json")) problems.push("--json saved into memory");
if (memoryAfterRefusal !== memoryBefore) problems.push("refused add wrote memory");
if (!badSub.includes("unknown memory subcommand")) problems.push("subcommand wording");
if (!badAdd.includes("unknown flag")) problems.push("add flag wording");
if (!badShow.includes("--json goes before the skill name")) problems.push("show flag wording");
// Empty fixture: count 0 everywhere, not an error.
const emptyDir = join(fixture, "empty");
mkdirSync(emptyDir, { recursive: true });
for (const cmd of [["memory"], ["commands"], ["instructions"], ["skills"], ["hooks"]]) {
  const value = JSON.parse(run([...cmd, "--json"], emptyDir));
  if (value.count !== 0) problems.push(`empty ${cmd[0]} count`);
}
const emptyShow = JSON.parse(run(["memory", "show", "--json"], emptyDir));
if (emptyShow.rendered !== null) problems.push("empty rendered null");
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  process.exit(1);
}

const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of ['"scope": "project"', '"count": 1', "Deploy freeze",
                      '"mode": "plan"', '"name": "review"',
                      '"project_hooks_enabled": false',
                      "unknown memory subcommand", "unknown flag",
                      '"added": true', "--json goes before the skill name"]) {
  if (!shown.includes(needle)) {
    console.error(`output is missing ${JSON.stringify(needle)} -- refusing to render`);
    console.error(shown);
    process.exit(1);
  }
}
const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0d1117;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Project context as JSON (boc memory / commands / instructions / skills / hooks)</h1>
<p>Real CLI output against a throwaway fixture project: all five commands used to ignore unrecognised arguments, so --json and typo'd subcommands printed the human list and <i>memory add --json</i> saved the literal flag into memory. Now each speaks --json (list JSON is an index without bodies; load errors travel in the payload), unknown subcommands, flags and extras are refused by name, and a refused add writes nothing. The project hook stays disabled until opt-in, and the JSON says so.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "context-json.html");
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
  .filter(Boolean)
  .find((c) => (c.includes("/") ? existsSync(c) : true));
if (!chrome) { console.error("no Chromium binary found (set CHROME_BIN)"); process.exit(2); }
const out = join(root, "docs", "screenshots", "context-json.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,2700",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/context-json.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
