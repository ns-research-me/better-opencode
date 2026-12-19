#!/usr/bin/env node
/* Regenerate docs/screenshots/compact-history.png from REAL
 * `boc sessions compact-history` output against a throwaway
 * fixture config (the developer's real sessions are never read
 * or written). Round 92: manual context compaction — dry run by
 * default previewing message/token counts, --yes replaces the
 * older history with one offline extractive summary (no model
 * contacted), a tiny session is a refused no-op, and strict
 * argument refusals name the flag. Preview-changes-nothing, the
 * applied transcript shape (summary + kept tail, via export),
 * JSON shape and refusals are asserted before rendering.
 * Usage: node scripts/screenshot-compact-history.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-compact-history-shot-"));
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
filler = (" The parser keeps the strict trailing-comma check for real input"
          " while the fixture exercises the relaxed path, and the lexer, the"
          " permission gate and the diff pane all stay in sync.")
long_msgs = [{"role": "system", "content": "project instructions"}]
for i in range(1, 9):
    long_msgs.append({"role": "user", "content": f"Old question {i} about the parser." + filler})
    long_msgs.append({"role": "assistant", "content": f"Old answer {i} with the fix." + filler})
long_msgs.append({"role": "user", "content": "Recent: does the test pass now?"})
long_msgs.append({"role": "assistant", "content": "Recent: yes, parser_test is green."})
rows = [
  ("22222222-2222-2222-2222-222222222222", "Fix the failing parser test", long_msgs),
  ("22223333-3333-3333-3333-333333333333", "Tiny chat",
   [{"role": "user", "content": "hi"}, {"role": "assistant", "content": "hello"}]),
]
for sid, title, msgs in rows:
    db.execute("INSERT INTO sessions (id, title, project_path, created_at, updated_at)"
               " VALUES (?,?,?,?,?)", (sid, title, "/tmp/proj", now, now))
    for m in msgs:
        db.execute("INSERT INTO messages (session_id, payload, created_at)"
                   " VALUES (?,?,?)", (sid, json.dumps(m), now))
db.commit()
`, join(fixture, "config", "better-opencode", "sessions.db")]);

const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");
const showBefore = JSON.parse(run(["sessions", "show", "22222222", "--json"]));
show("boc sessions compact-history 22222222   # preview only, nothing changes",
  run(["sessions", "compact-history", "22222222"]));
const showAfterPreview = JSON.parse(run(["sessions", "show", "22222222", "--json"]));
if (showAfterPreview.messages !== showBefore.messages ||
    showAfterPreview.payload_bytes !== showBefore.payload_bytes) {
  console.error("dry-run preview changed the transcript -- refusing to render");
  process.exit(1);
}
const previewJson = JSON.parse(run(["sessions", "compact-history", "22222222", "--json"]));
show("boc sessions compact-history 22222222 --yes   # summarize the older history",
  run(["sessions", "compact-history", "22222222", "--yes"]));
const exportAfter = run(["sessions", "export", "22222222"]);
show("boc sessions compact-history 22223333 --yes   # tiny: refused no-op",
  run(["sessions", "compact-history", "22223333", "--yes"]));
const bogus = runFail(["sessions", "compact-history", "22222222", "--keep", "many"]);
show("boc sessions compact-history 22222222 --keep many   # refused by name", bogus);
show("boc help sessions compact-history", run(["help", "sessions", "compact-history"]));

const problems = [];
if (previewJson.dry_run !== true || previewJson.compacted !== false) problems.push("preview flags");
if (previewJson.would_compact !== true || previewJson.skip_reason !== null) problems.push("preview would_compact");
if (previewJson.messages_before !== 19) problems.push("preview messages_before " + previewJson.messages_before);
if (previewJson.removed_count !== 12) problems.push("preview removed " + previewJson.removed_count);
if (previewJson.kept_recent !== 6) problems.push("preview kept " + previewJson.kept_recent);
if (!(previewJson.candidate_tokens_after < previewJson.tokens_before)) problems.push("preview tokens shrink");
if (!exportAfter.includes("[Context summary")) problems.push("summary persisted");
if (!exportAfter.includes("Recent: yes, parser_test is green.")) problems.push("recent tail kept");
/* The summary excerpts old text by design; the stored count is
 * the proof the 12 messages themselves were replaced. */
const shownAfter = JSON.parse(run(["sessions", "show", "22222222", "--json"]));
if (shownAfter.messages !== 8) problems.push("stored messages " + shownAfter.messages);
if (!bogus.includes("--keep needs a message count")) problems.push("bogus wording");
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  process.exit(1);
}

const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of ["would compact:",
                      "messages: 19 -> 8",
                      "12 older replaced by one summary",
                      "dry run — nothing was changed",
                      "compacted:",
                      "no model was contacted",
                      "not compacted:",
                      "nothing older than the 6 kept message(s)",
                      "--keep needs a message count",
                      "compact-history <id> [--keep <n>] [--yes] [--json]"]) {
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
</style><main><h1>Manual compaction (boc sessions compact-history)</h1>
<p>Real CLI output against a throwaway fixture: preview first (dry run, exact message and estimated-token counts), --yes replaces the older history with one offline extractive summary — no model contacted, system messages and the recent tail verbatim. A tiny session is a refused no-op, bad flags are refused by name. Not "sessions compact", which reclaims database disk.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "compact-history.html");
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

const out = join(root, "docs", "screenshots", "compact-history.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1320",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/compact-history.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
