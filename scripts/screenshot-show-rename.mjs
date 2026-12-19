#!/usr/bin/env node
/* Regenerate docs/screenshots/show-rename.png from REAL
 * `boc sessions show` / `boc sessions rename` output against
 * a throwaway fixture config (the developer's real sessions
 * are never read or written). Round 37: inspect one session
 * headlessly (state, binding, dates, message/system counts,
 * stored payload, tasks by status, recorded usage with
 * unpriced records counted) and rename it from the terminal
 * — trimmed, validated, and not counted as activity, so
 * last-activity and list order do not move. JSON fields,
 * updated_at stability and the refusal paths are asserted
 * before rendering.
 * Usage: node scripts/screenshot-show-rename.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-show-rename-shot-"));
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
  ("11112222-2222-2222-2222-222222222222", "Plan the release", 60,
   None, None, "/tmp/proj", None, None,
   [{"role": "user", "content": "what is left before a first release?"}]),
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
           (rows[0][0], json.dumps([
               {"id": "t1", "content": "reproduce", "status": "completed",
                "priority": "high"},
               {"id": "t2", "content": "fix the lexer",
                "status": "in_progress", "priority": "high"},
               {"id": "t3", "content": "add a regression test",
                "status": "pending", "priority": "medium"}]), now))
db.execute("INSERT INTO usage_events (session_id, preset, model,"
           " prompt_tokens, completion_tokens, total_tokens, cost_usd, created_at)"
           " VALUES (?,?,?,?,?,?,?,?)",
           (rows[0][0], "inferway", "qwen", 100, 50, 150, 0.0, now - 89 * day))
db.execute("INSERT INTO usage_events (session_id, preset, model,"
           " prompt_tokens, completion_tokens, total_tokens, cost_usd, created_at)"
           " VALUES (?,?,?,?,?,?,?,?)",
           (rows[0][0], "zen", "mystery", 10, 5, 15, None, now - 89 * day))
db.commit()
`, join(fixture, "config", "better-opencode", "sessions.db")]);

const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");
show("boc sessions show 11111111   # inspect one session, read-only",
  run(["sessions", "show", "11111111"]));
const before = JSON.parse(run(["sessions", "show", "11111111", "--json"]));
show("boc sessions rename 11111111 Parser fix, verified   # rename by unique prefix",
  run(["sessions", "rename", "11111111", "Parser", "fix,", "verified"]));
const after = JSON.parse(run(["sessions", "show", "11111111", "--json"]));
show("boc sessions show 11111111   # new title; last-activity unchanged",
  run(["sessions", "show", "11111111"]));
const ambiguous = runFail(["sessions", "show", "1111"]);
show("boc sessions show 1111   # refused: ambiguous prefix", ambiguous);
const empty = runFail(["sessions", "rename", "11111111", "   "]);
show('boc sessions rename 11111111 "   "   # refused: empty title', empty);
const missing = runFail(["sessions", "rename", "99999999", "Nope"]);
show("boc sessions rename 99999999 Nope   # refused: no such session", missing);

const problems = [];
if (before.title !== "Fix the parser") problems.push(`before title ${before.title}`);
if (before.state !== "pinned" || before.pinned !== true) problems.push("before state");
if (before.worktree_branch !== "boc/fix-parser") problems.push("worktree branch");
if (before.messages !== 3 || before.system_messages !== 1) problems.push("message counts");
if (!(before.payload_bytes > 0)) problems.push("payload bytes");
if (before.todos.total !== 3 || before.todos.pending !== 1 ||
    before.todos.in_progress !== 1 || before.todos.completed !== 1 ||
    before.todos.cancelled !== 0) {
  problems.push(`todos ${JSON.stringify(before.todos)}`);
}
if (before.usage.events !== 2 || before.usage.total_tokens !== 165) problems.push("usage totals");
if (before.usage.cost_usd !== 0) problems.push(`cost ${before.usage.cost_usd}`);
if (before.usage.events_without_cost !== 1) problems.push("unpriced count");
if (after.title !== "Parser fix, verified") problems.push(`after title ${after.title}`);
if (after.updated_at_ms !== before.updated_at_ms) {
  problems.push("rename bumped updated_at (would reset the stale clock)");
}
if (after.created_at_ms !== before.created_at_ms) problems.push("created_at moved");
if (!ambiguous.includes("ambiguous")) problems.push("ambiguous wording");
if (!empty.includes("must not be empty")) problems.push("empty wording");
if (!missing.includes("no session matches")) problems.push("missing wording");
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  console.error(JSON.stringify({ before, after }, null, 2));
  process.exit(1);
}

const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of ["[pinned]",
                      "worktree: boc/fix-parser",
                      "messages: 3 (1 system)",
                      "tasks:    3 (1 pending, 1 in progress, 1 completed, 0 cancelled)",
                      "usage:    2 record(s), 110 prompt + 55 completion = 165 tokens",
                      "1 record(s) without known pricing",
                      '"Fix the parser" -> "Parser fix, verified"',
                      "renaming is organisation, not activity",
                      "ambiguous",
                      "must not be empty"]) {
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
</style><main><h1>Inspect and rename a session (boc sessions show / rename)</h1>
<p>Real CLI output against a throwaway fixture: show reports state, project/worktree binding, dates, message and system-message counts, stored payload bytes, tasks by status and recorded usage (unpriced records counted, never guessed). Rename trims and validates the title and does not count as activity — last-activity and list order stay put. Ambiguous prefixes, empty titles and unknown ids are refused.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "show-rename.html");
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

const out = join(root, "docs", "screenshots", "show-rename.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1080",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/show-rename.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
