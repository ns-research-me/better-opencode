#!/usr/bin/env node
/* Regenerate docs/screenshots/share.png from REAL
 * `boc share` output against a throwaway fixture
 * sessions DB (XDG_CONFIG_HOME in a temp dir; nothing
 * contacted, nothing uploaded). Round 370: local-first
 * sharing — create mints a self-contained redacted
 * boc-share:v1: link, open renders it storing nothing,
 * list names the local registry, unshare revokes in
 * this library and open then refuses. Fixture secrets
 * are asserted absent from every shown line and from
 * the decoded bundle before anything renders.
 * Usage: node scripts/screenshot-share.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-share-shot-"));
const configHome = join(fixture, "config");
const configDir = join(configHome, "better-opencode");
mkdirSync(configDir, { recursive: true });
const env = { ...process.env, HOME: fixture, XDG_CONFIG_HOME: configHome };
delete env.OPENCODE_CONFIG; delete env.OPENCODE_CONFIG_DIR;
const run = (args, opts = {}) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env, cwd: fixture, input: opts.input });
  if (!opts.expectFail && r.status !== 0) {
    throw new Error(`boc ${args.join(" ")}: exit ${r.status}: ${r.stderr}`);
  }
  if (opts.expectFail && r.status === 0) {
    throw new Error(`boc ${args.join(" ")}: expected failure`);
  }
  return { stdout: (r.stdout || "").trimEnd(), stderr: (r.stderr || "").trimEnd(), status: r.status };
};

run(["sessions"]);
const seed = `
import json, sqlite3, sys
db = sqlite3.connect(sys.argv[1])
sid = "12345678-1234-1234-1234-123456789abc"
db.execute("INSERT INTO sessions (id, title, project_path, worktree_repo, worktree_branch, created_at, updated_at) VALUES (?,?,?,?,?,?,?)",
  (sid, "Fix the auth redirect", "/home/fixture/secret-proj", None, None, 1700000000000, 1700000060000))
msgs = [
  {"role": "system", "content": "fixture system instructions"},
  {"role": "user", "content": "the redirect loops after login, key is sk-fixturesecret1234567890"},
  {"role": "assistant", "content": "Found it: the callback drops the next parameter.",
   "reasoning": "fixture private thinking",
   "tool_calls": [{"id": "call_1", "name": "bash",
                   "arguments": {"command": "grep -rn callback /home/fixture/secret-proj/src",
                                 "api_key": "fixture-tool-secret"}}]},
  {"role": "tool", "content": "src/auth.rs:42 callback(next)", "tool_call_id": "call_1"},
]
for m in msgs:
    db.execute("INSERT INTO messages (session_id, payload, created_at) VALUES (?,?,?)",
               (sid, json.dumps(m), 1700000060000))
db.commit()
`;
execFileSync("python3", ["-c", seed, join(configDir, "sessions.db")], { encoding: "utf8" });

const created = run(["share", "create", "12345678"]);
const link = created.stdout.trim();
const problems = [];
const expect = (cond, label) => { if (!cond) problems.push(label); };
expect(link.startsWith("boc-share:v1:"), "link prefix");
expect(created.stderr.includes("local-first share"), "stderr local-first note");
expect(created.stderr.includes("nothing was uploaded"), "stderr no-upload note");
const decoded = Buffer.from(link.slice("boc-share:v1:".length), "base64url").toString("utf8");
for (const secret of ["sk-fixturesecret1234567890", "fixture-tool-secret",
    "fixture system instructions", "fixture private thinking",
    "/home/fixture", "secret-proj"]) {
  expect(!decoded.includes(secret), `bundle leaks ${secret}`);
  expect(!created.stderr.includes(secret), `report leaks ${secret}`);
}
expect(decoded.includes('"hosted":false'), "hosted false in bundle");
expect(decoded.includes("[redacted]"), "redaction marker in bundle");

const opened = run(["share", "open", link]);
expect(opened.stdout.includes("# Fix the auth redirect"), "open title");
expect(opened.stdout.includes("Hosted: no"), "open hosted line");
expect(opened.stdout.includes("the callback drops the next parameter"), "open transcript");
expect(!opened.stdout.includes("sk-fixturesecret"), "open leaks secret");

const listed = run(["share", "list"]);
expect(listed.stdout.includes("Fix the auth redirect"), "list title");
expect(listed.stdout.includes("local registry only"), "list honesty");

const shareId = JSON.parse(decoded).share_id;
const unshared = run(["share", "unshare", shareId]);
expect(unshared.stdout.includes("cannot be recalled"), "unshare honesty");
const refused = run(["share", "open", link], { expectFail: true });
expect(refused.stderr.includes("unshared in this library"), "revoked open refuses");

const help = run(["help", "share", "create"]);
expect(help.stdout.includes("Nothing is uploaded"), "help no-upload");
const completions = run(["completions", "bash"]);
expect(completions.stdout.includes("share"), "completions carry share");

const shown = [
  "$ boc share create 12345678",
  link.slice(0, 72) + "… (" + link.length + " chars, whole redacted transcript inside)",
  created.stderr,
  "",
  "$ boc share open <link>",
  opened.stdout,
  "",
  "$ boc share list",
  listed.stdout,
  "",
  "$ boc share unshare " + shareId,
  unshared.stdout,
  "",
  "$ boc share open <link>   # after unshare",
  refused.stderr.trim(),
].join("\n").split(fixture).join("<fixture>");
for (const secret of ["sk-fixturesecret1234567890", "fixture-tool-secret",
    "fixture system instructions", "fixture private thinking", "secret-proj"]) {
  expect(!shown.includes(secret), `shown leaks ${secret}`);
}
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  console.error(shown);
  process.exit(1);
}

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Local-first share links (boc share)</h1>
<p>Real CLI output against a throwaway fixture (round 370, smallest missing build first). Create mints a self-contained redacted boc-share:v1: link — system messages, reasoning and the project binding omitted, known secret shapes and home paths replaced, counts reported, nothing uploaded. Open renders it storing nothing, list names the local registry, unshare revokes in this library and open then refuses; handed-out copies cannot be recalled and the output says so. Fixture secrets were asserted absent before rendering.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "share.html");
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

const out = join(root, "docs", "screenshots", "share.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"),
  "--window-size=1280,1620",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/share.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
