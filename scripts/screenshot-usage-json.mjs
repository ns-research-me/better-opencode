#!/usr/bin/env node
/* Regenerate docs/screenshots/usage-json.png from REAL
 * `boc usage [--json] [--recent <n>]` output against a
 * throwaway fixture config (the developer's real sessions are
 * never read or written). Round 40: `boc usage --json` used to
 * take --json as the session id and silently report zeroes for
 * a session named "--json"; a typo'd id did the same, and the
 * recent-calls list core computes was never shown. Now flags
 * parse anywhere, the id resolves by unique prefix with
 * unknown ids refused, JSON keeps provider-omitted fields
 * null and labels partial cost via unknown_cost_calls, and
 * --recent (0-1000, default 10) lists recent calls in text
 * too. Round 272: title/compaction/summary job calls record
 * by kind beside turn steps (a legacy NULL-kind row reads as
 * turn); by_kind + recent kind labels asserted too. Round
 * 273: delegated child steps record as kind `subagent`
 * beside turn steps. Round 275: the child step is
 * attributed to its stored child session while the
 * parent stays the accounting owner — `boc usage
 * <child>` shows the subset, library/parent totals
 * count it once. Shapes,
 * prefix scoping, recent cap and refusals are asserted
 * before rendering.
 * Usage: node scripts/screenshot-usage-json.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-usage-json-shot-"));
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

// Empty library first: zero totals JSON, not an error — and
// --json is a flag now, not a session id.
const empty = JSON.parse(run(["usage", "--json"]));

// Let the CLI create the schema, then seed fixture usage:
// a free lane ($0), a priced model, and an unknown-pricing
// total-only report (null split, null cost).
execFileSync("python3", ["-c", `
import sqlite3, sys, time
db = sqlite3.connect(sys.argv[1])
now = int(time.time() * 1000)
hour = 3_600_000
for sid, title in [("11111111-1111-1111-1111-111111111111", "Fix the parser"),
                   ("22222222-2222-2222-2222-222222222222", "Parser benchmarks")]:
    db.execute("INSERT INTO sessions (id, title, created_at, updated_at)"
               " VALUES (?,?,?,?)", (sid, title, now - 8 * hour, now - hour))
# Round 275: the stored child session that ran the
# subagent step below.
db.execute("INSERT INTO sessions (id, title, created_at, updated_at,"
           " parent_session_id, agent_name) VALUES (?,?,?,?,?,?)",
           ("33333333-3333-3333-3333-333333333333",
            "@explore: find TrailingComma handling", now - 2 * hour,
            now - 90 * 60_000,
            "11111111-1111-1111-1111-111111111111", "explore"))
rows = [
  ("11111111-1111-1111-1111-111111111111", "title", "inferway", "qwen/title-model", 900, 100, 1000, 0.0, now - 6 * hour, None),
  ("11111111-1111-1111-1111-111111111111", "turn", "inferway", "qwen-uncensored", 1200, 800, 2000, 0.0, now - 5 * hour, None),
  ("11111111-1111-1111-1111-111111111111", "compaction", "inferway", "qwen/compact-model", 5000, 400, 5400, 0.0, now - 4 * hour, None),
  ("11111111-1111-1111-1111-111111111111", "turn", "opencode-zen", "big-model", 10000, 2000, 12000, 0.06, now - 3 * hour, None),
  ("11111111-1111-1111-1111-111111111111", "summary", "inferway", "qwen/summary-model", 4600, 600, 5200, 0.0, now - 2 * hour, None),
  # Rounds 273/275: a delegated child step on the turn
  # model, owned by the parent, attributed to the child.
  ("11111111-1111-1111-1111-111111111111", "subagent", "inferway", "qwen-uncensored", 3000, 500, 3500, 0.0, now - 90 * 60_000, "33333333-3333-3333-3333-333333333333"),
  # Legacy row: NULL kind reads back as turn (round 272).
  ("22222222-2222-2222-2222-222222222222", None, "opencode-zen", "mystery", None, None, 500, None, now - hour, None),
]
db.executemany("INSERT INTO usage_events (session_id, kind, preset, model,"
               " prompt_tokens, completion_tokens, total_tokens, cost_usd, created_at,"
               " child_session_id)"
               " VALUES (?,?,?,?,?,?,?,?,?,?)", rows)
db.commit()
`, join(fixture, "config", "better-opencode", "sessions.db")]);

const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");
show("boc usage   # all + per-model + by-kind, unknown pricing counted",
  run(["usage"]));
const prefixJson = run(["usage", "11111111", "--json", "--recent", "1"]);
show("boc usage 11111111 --json --recent 1   # unique prefix scopes the session",
  prefixJson);
show("boc usage --recent 3   # recent calls in text too, subagent/job kinds labelled",
  run(["usage", "--recent", "3"]));
show("boc usage 33333333   # child scope: attributed subset, counted once",
  run(["usage", "33333333"]));
const unknown = runFail(["usage", "99999999"]);
show("boc usage 99999999   # refused: no plausible-looking zeroes for a typo", unknown);
const badRecent = runFail(["usage", "--recent", "1001"]);
show("boc usage --recent 1001   # refused: 0 to 1000", badRecent);

const problems = [];
if (empty.all.calls !== 0 || empty.session !== null || empty.session_id !== null) {
  problems.push("empty usage json");
}
if (empty.recent_limit !== 10 || empty.recent.length !== 0) problems.push("empty recent");
const scoped = JSON.parse(prefixJson);
if (scoped.session_id !== "11111111-1111-1111-1111-111111111111") problems.push("prefix resolved");
if (scoped.all.calls !== 7 || scoped.all.unknown_cost_calls !== 1) problems.push("all totals");
if (scoped.session.calls !== 6 || scoped.session.total_tokens !== 29100) {
  problems.push("session totals");
}
if (scoped.by_model.length !== 6 || scoped.by_model[0].model !== "big-model") {
  problems.push("by_model order");
}
const kinds = Object.fromEntries(scoped.by_kind.map((r) => [r.kind, r.calls]));
if (kinds.turn !== 3 || kinds.subagent !== 1 || kinds.title !== 1 ||
    kinds.compaction !== 1 || kinds.summary !== 1) {
  problems.push("by_kind split");
}
if (scoped.recent[0].kind !== "turn") problems.push("legacy NULL kind reads turn");
if (scoped.recent.length !== 1 || scoped.recent[0].model !== "mystery") {
  problems.push("recent cap/newest");
}
if (scoped.recent[0].prompt_tokens !== null || scoped.recent[0].cost_usd !== null) {
  problems.push("unknowns stay null");
}
const childScoped = JSON.parse(run(["usage", "33333333", "--json", "--recent", "7"]));
if (childScoped.session.calls !== 1 || childScoped.session.total_tokens !== 3500) {
  problems.push("child subset scope");
}
if (childScoped.all.calls !== 7) problems.push("child scope counted once in all");
const attributed = childScoped.recent.find((r) => r.kind === "subagent");
if (!attributed || attributed.session_id !== "11111111-1111-1111-1111-111111111111" ||
    attributed.child_session_id !== "33333333-3333-3333-3333-333333333333") {
  problems.push("attribution fields");
}
const all = JSON.parse(run(["usage", "--json"]));
if (all.session !== null || all.recent.length !== 7) problems.push("unscoped json");
const none = JSON.parse(run(["usage", "--json", "--recent", "0"]));
if (none.recent.length !== 0 || none.recent_limit !== 0) problems.push("recent 0");
if (!unknown.includes("no session matching")) problems.push("unknown wording");
if (!badRecent.includes("0 to 1000")) problems.push("recent wording");
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  process.exit(1);
}

const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of ["all sessions: 7 call(s)", "unknown pricing",
                      "kind: subagent: 1 call(s)", "[subagent]",
                      "kind: title: 1 call(s)", "kind: compaction: 1 call(s)",
                      "[summary job]", '"kind": "turn"',
                      '"session_id": "11111111-1111-1111-1111-111111111111"',
                      '"unknown_cost_calls": 1', '"prompt_tokens": null',
                      "recent calls (newest first, up to 3)",
                      "subagent child of 11111111-1111-1111-1111-111111111111",
                      "subset of the parent/library totals, counted once",
                      "child 33333333-3333-3333-3333-333333333333",
                      "no session matching", "0 to 1000"]) {
  if (!shown.includes(needle)) {
    console.error(`output is missing ${JSON.stringify(needle)} -- refusing to render`);
    console.error(shown);
    process.exit(1);
  }
}

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Usage as JSON (boc usage --json --recent)</h1>
<p>Real CLI output against a throwaway fixture: boc usage --json used to take --json as the session id and silently report zeroes; a typo'd id did the same, and the recent-calls list was never shown. Now flags parse anywhere, the id resolves by unique prefix with unknown ids refused, JSON keeps provider-omitted fields null and labels partial cost via unknown_cost_calls, and --recent 0-1000 (default 10) lists recent calls in text too. Round 272: title/compaction/summary job calls record by kind beside turn steps (by_kind split, kind labels on recent rows; a legacy row with no kind reads as turn). Round 273: delegated subagent child steps record as kind subagent on the turn provider/model they actually ran on. Round 275: the step is attributed to its stored child session while the parent stays the accounting owner, so boc usage &lt;child&gt; shows the subset and library/parent totals count it once.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "usage-json.html");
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

const out = join(root, "docs", "screenshots", "usage-json.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,5600",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/usage-json.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
