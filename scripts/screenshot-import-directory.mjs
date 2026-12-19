#!/usr/bin/env node
/* Regenerate docs/screenshots/import-directory.png from REAL
 * `boc sessions import --directory <dir>` output against
 * throwaway fixture config dirs (the developer's real sessions
 * are never read or written).
 * Round 363: OpenCode documents `session import <file>
 * --directory ~/code/project` — import into a specific
 * directory. Here import only dropped the export's binding or
 * kept it verbatim with --keep-project, so a session exported
 * on another machine (or from a worktree that no longer
 * exists) could not land bound to the folder it now belongs
 * to. Now --directory binds the imported session to that
 * existing folder (~/ expands, relative resolves against the
 * process folder, canonicalised, never created), replacing
 * the export's project/worktree binding, and contradicts
 * --keep-project.
 * This script asserts: a worktree-bound export imports bound
 * to ~/code/project with the replaced binding named and no
 * worktree carried over; --json carries directory only when
 * the flag is set (plain import JSON has no such field and
 * stays unbound); a relative --directory canonicalises;
 * --skip-duplicates skips by content and reports the
 * directory not applied, storing nothing; missing-folder,
 * file, contradicting and duplicate-flag refusals store
 * nothing, create nothing, and never echo junk values.
 * Usage: node scripts/screenshot-import-directory.mjs */
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, realpathSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
/* Always build first: a stale binary would screenshot the
 * previous round's behaviour. */
const cargo = process.env.CARGO || join(homedir(), ".cargo", "bin", "cargo");
execFileSync(existsSync(cargo) ? cargo : "cargo", ["build", "-p", "boc-cli"],
  { cwd: root, stdio: "inherit" });

const fixture = mkdtempSync(join(tmpdir(), "boc-importdir-shot-"));
const target = join(fixture, "code", "project");
mkdirSync(target, { recursive: true });
const canonicalTarget = realpathSync(target);
const envFor = (name) => ({
  ...process.env,
  HOME: fixture,
  XDG_CONFIG_HOME: join(fixture, name),
});
const lines = [];
const run = (label, args, env, { expectFail = false, show = true, cwd = fixture } = {}) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env, cwd });
  const out = (r.stdout || "").trimEnd();
  const err = (r.stderr || "").trimEnd();
  if (!expectFail && r.status !== 0) throw new Error(`${label}: exit ${r.status}: ${err}`);
  if (expectFail && r.status === 0) throw new Error(`${label}: expected failure, got: ${out}`);
  if (show) {
    lines.push(`$ boc ${args.join(" ")}`);
    if (out) lines.push("# stdout:", out);
    if (err) lines.push("# stderr:", err);
    lines.push(`[exit ${r.status}]`, "");
  }
  return { stdout: out, stderr: err, status: r.status };
};
const assert = (cond, msg) => { if (!cond) throw new Error(msg); };
const sessionCount = (env) =>
  JSON.parse(run("list", ["sessions", "--json"], env, { show: false }).stdout).count;

/* Seed an "old machine" library: one worktree-bound session,
 * exported to JSON the way a backup from elsewhere arrives. */
const oldEnv = envFor("old-machine");
run("seed schema", ["sessions"], oldEnv, { show: false });
execFileSync("python3", ["-c", `
import json, sqlite3, sys
db = sqlite3.connect(sys.argv[1])
db.execute("INSERT INTO sessions (id, title, project_path, worktree_repo, worktree_branch, created_at, updated_at) VALUES (?,?,?,?,?,?,?)",
           ("11111111-1111-1111-1111-111111111111", "Fix the parser",
            "/old-machine/wt", "/old-machine/repo", "boc/fix-parser",
            1700000000000, 1700000060000))
for m in [{"role": "user", "content": "why does the parser drop the last token?"},
          {"role": "assistant", "content": "The lexer stops one byte early."}]:
    db.execute("INSERT INTO messages (session_id, payload, created_at) VALUES (?,?,?)",
               ("11111111-1111-1111-1111-111111111111", json.dumps(m), 1700000060000))
db.commit()
`, join(fixture, "old-machine", "better-opencode", "sessions.db")]);
const exportFile = join(fixture, "fix-the-parser.json");
run("export", ["sessions", "export", "11111111", "--format", "json", "--out", exportFile],
  oldEnv, { show: false });

const env = envFor("new-machine");

/* 1. The documented form: import into ~/code/project. */
const first = run("import --directory",
  ["sessions", "import", exportFile, "--directory", "~/code/project"], env);
assert(first.stdout.includes(`project:  ${canonicalTarget} (--directory)`),
  "bound project line missing: " + first.stdout);
assert(first.stdout.includes('the export\'s own binding "/old-machine/wt" was replaced'),
  "replaced binding not named: " + first.stdout);
assert(sessionCount(env) === 1, "one session stored");
const listed = JSON.parse(run("list json", ["sessions", "--json"], env, { show: false }).stdout).sessions;
assert(listed[0].project_path === canonicalTarget, "binding stored canonically");
assert(!listed[0].worktree_repo && !listed[0].worktree_branch,
  "worktree binding must not carry over");

/* 2. --json carries directory (canonical) only when set. */
const jsonImport = run("import --directory --json",
  ["sessions", "import", exportFile, "--directory=code/project", "--json"], env);
const report = JSON.parse(jsonImport.stdout);
assert(report.directory === canonicalTarget, "json directory canonical: " + jsonImport.stdout);
assert(report.dropped_project_path === "/old-machine/wt", "json dropped path");
assert(report.session.project_path === canonicalTarget, "json session binding");
assert(report.keep_project === false, "json keep_project false");

/* 3. Plain import unchanged: unbound, no directory field. */
const plain = run("plain import --json",
  ["sessions", "import", exportFile, "--json"], env, { show: false });
const plainReport = JSON.parse(plain.stdout);
assert(!("directory" in plainReport), "plain import JSON gained a directory field");
assert(plainReport.session.project_path === null, "plain import stays unbound");

/* 4. --skip-duplicates compares content, not the folder:
 * skipped, directory reported not applied, nothing stored. */
const before = sessionCount(env);
const skipped = run("skip duplicates",
  ["sessions", "import", exportFile, "--directory", "~/code/project", "--skip-duplicates"], env);
assert(skipped.stdout.includes("--directory was not applied"), "skip note missing");
assert(sessionCount(env) === before, "skipped import stored something");

/* 5. Refusals store nothing and create nothing. */
const missing = join(fixture, "no-such-folder");
const missingRun = run("missing folder",
  ["sessions", "import", exportFile, "--directory", missing], env, { expectFail: true });
assert(missingRun.stderr.includes("never created"), "missing-folder wording");
assert(!existsSync(missing), "missing folder was created");
const fileRun = run("file as directory",
  ["sessions", "import", exportFile, "--directory", exportFile], env, { expectFail: true });
assert(fileRun.stderr.includes("is not a folder"), "file wording");
const contra = run("contradiction",
  ["sessions", "import", exportFile, "--keep-project", "--directory", "~/code/project"],
  env, { expectFail: true });
assert(contra.stderr.includes("contradict each other"), "contradiction wording");
const dup = run("duplicate flag",
  ["sessions", "import", exportFile, "--directory", "~/code/project", "--directory", "/tmp"],
  env, { expectFail: true });
assert(dup.stderr.includes("--directory given twice"), "duplicate wording");
assert(sessionCount(env) === before, "a refusal stored a session");

/* 6. Help names the flag. */
const help = run("help", ["help", "sessions"], env, { show: false });
assert(help.stdout.includes("--directory <dir>"), "help missing --directory");

const shown = lines.join("\n").trim();
for (const needle of ["(--directory)", "was replaced", '"directory":',
  "--directory was not applied", "never created", "contradict each other"]) {
  if (!shown.includes(needle)) {
    throw new Error(`output is missing ${JSON.stringify(needle)} -- refusing to render`);
  }
}
const esc = (t) => t.replace(/&/g, "&amp;").replace(/</g, "&lt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Import a session into a directory (boc sessions import --directory)</h1>
<p>Real CLI output against throwaway fixture libraries (round 363, OpenCode session import --directory). The export came from a worktree on another machine; it lands bound to the folder named here, and refusals store and create nothing.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "import-directory.html");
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
const out = join(root, "docs", "screenshots", "import-directory.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,2100",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/import-directory.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
