#!/usr/bin/env node
/* Regenerate docs/screenshots/delete.png from REAL
 * `boc sessions delete` output against a throwaway fixture
 * config (the developer's real sessions are never read or
 * written). Round 38: the sidebar delete, headlessly, with
 * the lifecycle safety shape — dry run by default previewing
 * exactly what cascades (messages, task list, recorded
 * usage) plus pinned/worktree warnings, --yes deletes one
 * named session permanently. Preview-changes-nothing, the
 * deleted session's absence, the survivor, JSON shape and
 * the refusal paths are asserted before rendering.
 * Usage: node scripts/screenshot-delete.mjs */
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
if (!existsSync(boc)) {
  execFileSync("cargo", ["build", "-p", "boc-cli"], { cwd: root, stdio: "inherit" });
}

const fixture = mkdtempSync(join(tmpdir(), "boc-delete-shot-"));
const env = { ...process.env, XDG_CONFIG_HOME: join(fixture, "config") };
const run = (args) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env });
  if (r.status !== 0) throw new Error(`boc ${args.join(" ")} failed: ${r.stderr}`);
  return (r.stderr + r.stdout).trimEnd();
};
const runFail = (args) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env });
  if (r.status === 0) throw new Error(`boc ${args.join(" ")} unexpectedly succeeded`);
  return (r.stderr + r.stdout).trimEnd();
};

// Let the CLI create the schema, then seed the fixture sessions.
run(["sessions"]);
execFileSync("python3", ["-c", `
import json, sqlite3, sys, time
db = sqlite3.connect(sys.argv[1])
now = int(time.time() * 1000)
day = 86_400_000
rows = [
  ("11111111-1111-1111-1111-111111111111", "Fix the parser", 90,
   now - 89 * day, None, "/tmp/proj", "/tmp/proj", "boc/fix-parser",
   [{"role": "system", "content": "project instructions"},
    {"role": "user", "content": "why does the parser drop the last token?"},
    {"role": "assistant", "content": "The lexer stops one byte early."}]),
  ("11112222-2222-2222-2222-222222222222", "Scratch experiment", 60,
   None, now - 30 * day, "/tmp/proj", None, None,
   [{"role": "user", "content": "try the throwaway idea"},
    {"role": "assistant", "content": "It did not pan out."}]),
]
for sid, title, created, pinned, archived, path, repo, branch, msgs in rows:
    db.execute("INSERT INTO sessions (id, title, project_path, worktree_repo,"
               " worktree_branch, created_at, updated_at, pinned_at, archived_at)"
               " VALUES (?,?,?,?,?,?,?,?,?)",
               (sid, title, path, repo, branch, now - created * day,
                now - (created - 1) * day, pinned, archived))
    for m in msgs:
        db.execute("INSERT INTO messages (session_id, payload, created_at)"
                   " VALUES (?,?,?)",
                   (sid, json.dumps(m), now - created * day))
db.execute("INSERT INTO session_todos (session_id, payload, updated_at)"
           " VALUES (?,?,?)",
           (rows[1][0], json.dumps([
               {"id": "t1", "content": "try it", "status": "completed",
                "priority": "low"}]), now))
db.execute("INSERT INTO usage_events (session_id, preset, model,"
           " prompt_tokens, completion_tokens, total_tokens, cost_usd, created_at)"
           " VALUES (?,?,?,?,?,?,?,?)",
           (rows[1][0], "inferway", "qwen", 40, 20, 60, 0.0, now - 59 * day))
db.commit()
`, join(fixture, "config", "better-opencode", "sessions.db")]);

const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");
const listBefore = run(["sessions"]);
show("boc sessions delete 11111111   # preview only: pinned + worktree warnings",
  run(["sessions", "delete", "11111111"]));
const previewJson = JSON.parse(run(["sessions", "delete", "11112222", "--json"]));
show("boc sessions delete 11112222   # preview the archived scratch session",
  run(["sessions", "delete", "11112222"]));
if (run(["sessions"]) !== listBefore) {
  console.error("dry-run preview changed the library -- refusing to render");
  process.exit(1);
}
const ambiguous = runFail(["sessions", "delete", "1111", "--yes"]);
show("boc sessions delete 1111 --yes   # refused: ambiguous prefix", ambiguous);
show("boc sessions delete 11112222 --yes   # delete it permanently",
  run(["sessions", "delete", "11112222", "--yes"]));
const listAfter = run(["sessions"]);
show("boc sessions   # scratch session gone, pinned parser session untouched", listAfter);
const missing = runFail(["sessions", "delete", "99999999", "--yes"]);
show("boc sessions delete 99999999 --yes   # refused: no such session", missing);

const problems = [];
if (previewJson.dry_run !== true || previewJson.deleted !== false) problems.push("preview json flags");
if (previewJson.session.title !== "Scratch experiment") problems.push("preview title");
if (previewJson.session.state !== "archived") problems.push("preview state");
if (previewJson.session.messages !== 2) problems.push("preview messages");
if (previewJson.session.todos.total !== 1) problems.push("preview todos");
if (previewJson.session.usage.events !== 1 || previewJson.session.usage.total_tokens !== 60) {
  problems.push("preview usage");
}
if (listAfter.includes("Scratch experiment")) problems.push("deleted session still listed");
if (!listAfter.includes("Fix the parser")) problems.push("pinned session missing after delete");
const gone = runFail(["sessions", "show", "11112222"]);
if (!gone.includes("no session matches")) problems.push("deleted session still showable");
if (!ambiguous.includes("ambiguous")) problems.push("ambiguous wording");
if (!missing.includes("no session matches")) problems.push("missing wording");
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  process.exit(1);
}

const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of ["would delete:",
                      "[pinned]",
                      "warning:  this session is pinned",
                      "worktree-bound (boc/fix-parser)",
                      "checkout and branch stay on disk",
                      "dry run — nothing was deleted",
                      "archive instead (reversible)",
                      "deleted:",
                      "Scratch experiment",
                      "permanent for this session",
                      "Fix the parser",
                      "ambiguous"]) {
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
</style><main><h1>Delete one session (boc sessions delete)</h1>
<p>Real CLI output against a throwaway fixture: delete is a dry run by default — the preview names everything that would cascade (messages, task list, recorded usage) and warns when the session is pinned or worktree-bound (checkout and branch stay on disk). --yes deletes that one session permanently; ambiguous prefixes and unknown ids are refused. Archiving stays the reversible option.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "delete.html");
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

const out = join(root, "docs", "screenshots", "delete.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1180",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/delete.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
