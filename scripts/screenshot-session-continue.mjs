#!/usr/bin/env node
/* Regenerate docs/screenshots/session-continue.png from REAL
 * `boc chat` output against a throwaway fixture (XDG_CONFIG_HOME
 * + a local mock OpenAI-compatible endpoint; the developer's
 * real config/keyring are never used).
 * Round 52: every headless turn used to create a brand-new
 * session — a conversation started in the app or an earlier
 * `boc chat` could not be continued from the terminal, and its
 * history/task list/project binding were unreachable headlessly.
 * Now `boc chat --session <id-or-prefix>` and `--continue`
 * (latest active session bound to cwd) continue it: history and
 * task list carry over, tools root at the session's
 * project/worktree folder (not wherever the terminal is), the
 * typed prompt is stored before the run so a failed turn stays
 * continuable, and archived sessions / unknown ids / missing
 * bound folders are refused before anything runs.
 * This script asserts: turn 1 creates a session; turn 2 by id
 * prefix from a DIFFERENT cwd sends turn 1's user+assistant
 * history (server-side, in order) and expands an @file mention
 * against the session's project folder; turn 3 via --continue
 * lands in the same session (one session, six messages at the
 * end — history never duplicated); after archiving, --session
 * is refused with zero extra requests.
 * Usage: node scripts/screenshot-session-continue.mjs */
import { execFile, execFileSync } from "node:child_process";
import { createServer } from "node:http";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";

const execFileAsync = promisify(execFile);
const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
if (!existsSync(boc)) execFileSync("cargo", ["build", "-p", "boc-cli"], { cwd: root, stdio: "inherit" });
const fixture = mkdtempSync(join(tmpdir(), "boc-continue-shot-"));
const project = join(fixture, "project");
const elsewhere = join(fixture, "elsewhere");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(project, { recursive: true });
mkdirSync(elsewhere, { recursive: true });
mkdirSync(configDir, { recursive: true });
writeFileSync(join(project, "notes.txt"), "the launch code is ORCHID-7\n");

const requests = [];
const server = createServer((req, res) => {
  let body = "";
  req.on("data", (chunk) => { body += chunk; });
  req.on("end", () => {
    const parsed = JSON.parse(body || "{}");
    requests.push(parsed);
    const reply = `Reply ${requests.length}.`;
    const chunk = (delta, finish) => "data: " + JSON.stringify({
      id: "chatcmpl-fixture", object: "chat.completion.chunk", model: "acme-1",
      choices: [{ index: 0, delta, finish_reason: finish }],
    }) + "\n\n";
    res.writeHead(200, { "content-type": "text/event-stream" });
    res.end(
      chunk({ role: "assistant", content: "" }, null) +
      chunk({ content: reply }, null) +
      chunk({}, "stop") +
      "data: " + JSON.stringify({
        id: "chatcmpl-fixture", object: "chat.completion.chunk", model: "acme-1",
        choices: [], usage: { prompt_tokens: 9, completion_tokens: 4, total_tokens: 13 },
      }) + "\n\n" +
      "data: [DONE]\n\n",
    );
  });
});
await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const port = server.address().port;

writeFileSync(join(configDir, "config.json"), JSON.stringify({
  default_model: "acme/acme-1",
  providers: [{
    id: "acme", name: "Acme (fixture)",
    base_url: `http://127.0.0.1:${port}/v1`,
    api_key_env: "ACME_API_KEY", models: ["acme-1"],
  }],
}, null, 2) + "\n");

const env = {
  ...process.env, HOME: fixture,
  XDG_CONFIG_HOME: join(fixture, "config"),
  ACME_API_KEY: "fixture-secret",
};
delete env.BOC_UPDATE_URL; delete env.BOC_ENABLE_PROJECT_HOOKS;
const lines = [];
const run = async (label, args, { cwd = project, expectFail = false, show = true } = {}) => {
  const r = await execFileAsync(boc, args, { env, encoding: "utf8", cwd, timeout: 30000 })
    .then(({ stdout, stderr }) => ({ stdout, stderr, status: 0 }))
    .catch((e) => ({ stdout: e.stdout || "", stderr: e.stderr || "", status: e.code ?? 1 }));
  const out = ((r.stderr || "") + (r.stdout || "")).trim();
  if (show) lines.push(`$ boc ${args.join(" ")}${cwd === elsewhere ? "   # run from a different folder" : ""}`, out, `[exit ${r.status}]`, "");
  if (expectFail && r.status === 0) throw new Error(`${label}: expected failure`);
  if (!expectFail && r.status !== 0) throw new Error(`${label}: exit ${r.status}: ${out}`);
  return { out, stdout: r.stdout || "", status: r.status };
};

try {
  const first = await run("turn1", ["chat", "--default", "remember", "the", "orchid"]);
  const id = first.out.match(/session (\S+) saved/)?.[1];
  if (!id) throw new Error("session id not printed: " + first.out);
  if (!first.out.includes("(2 messages total)")) throw new Error("turn 1 count wrong: " + first.out);

  // Turn 2 by prefix, from another folder: history must be sent
  // and @notes.txt must resolve against the session's project.
  const second = await run("turn2",
    ["chat", "--session", id.slice(0, 8), "--default", "what", "does", "@notes.txt", "say?"],
    { cwd: elsewhere });
  if (!second.out.includes("continuing with 2 prior message(s)")) {
    throw new Error("continue line missing: " + second.out);
  }
  if (!second.out.includes(`root ${project}`)) throw new Error("root is not the project: " + second.out);
  if (!second.out.includes("(4 messages total)")) throw new Error("turn 2 count wrong: " + second.out);
  const sent = requests[1].messages.map((m) => `${m.role}: ${typeof m.content === "string" ? m.content : JSON.stringify(m.content)}`);
  const joined = sent.join("\n");
  const i1 = joined.indexOf("remember the orchid");
  const i2 = joined.indexOf("Reply 1.");
  const i3 = joined.indexOf("ORCHID-7");
  if (!(i1 >= 0 && i2 > i1 && i3 > i2)) {
    throw new Error("history/mention not sent in order:\n" + joined);
  }

  // Turn 3 via --continue in the project folder.
  const third = await run("turn3", ["chat", "--continue", "--default", "and", "again"]);
  if (!third.out.includes(`session ${id} continued (6 messages total)`)) {
    throw new Error("turn 3 did not continue the same session: " + third.out);
  }
  if (requests.length !== 3) throw new Error(`expected 3 requests, got ${requests.length}`);

  const list = JSON.parse((await run("list", ["sessions", "--json"], { show: false })).stdout);
  if (list.count !== 1 || list.sessions[0].messages !== 6) {
    throw new Error("expected one 6-message session: " + JSON.stringify(list));
  }

  // Archived: refused by name, nothing contacted.
  await run("archive", ["sessions", "archive", id], { show: false });
  const refused = await run("archived", ["chat", "--session", id, "--default", "hello"], { expectFail: true });
  if (!refused.out.includes("is archived")) throw new Error("archived refusal wording: " + refused.out);
  const unknown = await run("unknown", ["chat", "--session", "zzzzzzzz", "--default", "hello"], { expectFail: true });
  if (!unknown.out.includes("no session matches")) throw new Error("unknown refusal wording: " + unknown.out);
  if (requests.length !== 3) throw new Error("a refusal contacted the endpoint");
} finally {
  server.close();
}

lines.push("# asserted server-side: turn 2 sent turn 1's history in order and the @notes.txt",
           "# mention expanded against the session's project folder, not the caller's cwd;",
           "# one session / six messages after three turns; refusals contacted nothing", "");

const shown = lines.join("\n")
  .replaceAll(`127.0.0.1:${port}`, "127.0.0.1:<port>")
  .replaceAll(fixture, "<fixture>");
const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0d1117;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Continue a session headlessly (boc chat --session / --continue)</h1>
<p>Real CLI output against a fixture config and local mock endpoint. Turn 1 creates a session; turn 2 continues it by id prefix from a different folder (history sent in order, @file mention resolved against the session's project — both asserted server-side); turn 3 continues via --continue. Archived and unknown sessions are refused before anything runs.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "session-continue.html");
writeFileSync(page, html);
const playwrightShells = (() => {
  try {
    const base = join(homedir(), ".cache", "ms-playwright");
    return readdirSync(base).filter((d) => d.startsWith("chromium_headless_shell"))
      .map((d) => join(base, d, "chrome-headless-shell-linux64", "chrome-headless-shell"));
  } catch { return []; }
})();
const chrome = [process.env.CHROME_BIN, ...playwrightShells, "google-chrome", "chromium", "chromium-browser"]
  .filter(Boolean).find((c) => (c.includes("/") ? existsSync(c) : true));
if (!chrome) { console.error("no Chromium binary found (set CHROME_BIN)"); process.exit(2); }
const out = join(root, "docs", "screenshots", "session-continue.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1500",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/session-continue.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
