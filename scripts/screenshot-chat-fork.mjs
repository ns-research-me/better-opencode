#!/usr/bin/env node
/* Regenerate docs/screenshots/chat-fork.png from REAL `boc`
 * output against a throwaway fixture (XDG_CONFIG_HOME + a local
 * mock OpenAI-compatible endpoint; the developer's real
 * config/keyring are never used).
 * Round 72: the terminal offered continue-in-place
 * (--session/--continue appends to the one transcript) or a
 * two-step `boc sessions fork` then `--session <new-id>`, so
 * trying a different direction headlessly either polluted the
 * original or needed id plumbing. Now
 * `boc chat --fork <id-or-prefix>` branches the session and
 * runs the turn in the fork: history + task list carry over,
 * tools root at its binding, usage is not copied, pin/archive
 * are not inherited (an archived source may be forked and
 * stays archived), --title names the fork, and the fork row
 * is created only after every refusal, so a refused turn
 * leaves no orphan copy. Contradicts
 * --session/--continue/--worktree/--cwd/--no-save.
 * --dry-run previews the fork and creates nothing; the
 * --json session/result lines report forked_from, and a
 * derived title's value is withheld (source only).
 * CLI-only; the desktop app forks from its sidebar.
 * This script asserts: a seeded session; the preview (action
 * fork, source, prior count, title null/source fork, 0
 * requests, no new session); a real --json fork turn (new id,
 * forked_from, derived "(fork)" title, the mock saw the
 * original history plus the new prompt, the original's
 * message count/title unchanged); --title naming a second
 * fork; forking the archived original (fork active, original
 * still archived); --fork inside a prompt stays prompt text;
 * session/continue/worktree/cwd/no-save/duplicate/unknown
 * refusals with zero requests and no session stored; key
 * absent throughout.
 * Usage: node scripts/screenshot-chat-fork.mjs */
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
const fixture = mkdtempSync(join(tmpdir(), "boc-fork-shot-"));
const project = join(fixture, "project");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(project, { recursive: true });
mkdirSync(configDir, { recursive: true });
writeFileSync(join(project, "notes.txt"), "fixture notes\n");

const requests = [];
const server = createServer((req, res) => {
  let body = "";
  req.on("data", (chunk) => { body += chunk; });
  req.on("end", () => {
    requests.push(JSON.parse(body || "{}"));
    const chunk = (delta, finish) => "data: " + JSON.stringify({
      id: "chatcmpl-fixture", object: "chat.completion.chunk", model: "acme-1",
      choices: [{ index: 0, delta, finish_reason: finish }],
    }) + "\n\n";
    const usage = "data: " + JSON.stringify({
      id: "chatcmpl-fixture", object: "chat.completion.chunk", model: "acme-1",
      choices: [], usage: { prompt_tokens: 9, completion_tokens: 4, total_tokens: 13 },
    }) + "\n\n";
    res.writeHead(200, { "content-type": "text/event-stream" });
    res.end(chunk({ role: "assistant", content: "" }, null) +
      chunk({ content: "Plain reply from the mock." }, null) +
      chunk({}, "stop") + usage + "data: [DONE]\n\n");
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
  ACME_API_KEY: "fixture-key-never-shown",
};
delete env.BOC_UPDATE_URL; delete env.BOC_ENABLE_PROJECT_HOOKS;
const lines = [];
const run = async (label, args, { expectFail = false, show = true } = {}) => {
  const r = await execFileAsync(boc, args, { env, encoding: "utf8", cwd: project, timeout: 60000 })
    .then(({ stdout, stderr }) => ({ stdout, stderr, status: 0 }))
    .catch((e) => ({ stdout: e.stdout || "", stderr: e.stderr || "", status: e.code ?? 1 }));
  if ((r.stdout + r.stderr).includes("fixture-key-never-shown")) {
    throw new Error(`${label} leaked the API key`);
  }
  if (show) {
    lines.push(`$ boc ${args.join(" ")}`);
    if (r.stdout.trim()) lines.push("# stdout:", r.stdout.trim());
    if (r.stderr.trim()) lines.push("# stderr:", r.stderr.trim());
    lines.push(`[exit ${r.status}]`, "");
  }
  if (!expectFail && r.status !== 0) throw new Error(`${label}: exit ${r.status}: ${r.stderr}`);
  if (expectFail && r.status === 0) throw new Error(`${label}: expected failure`);
  return r;
};
const sessions = async () =>
  JSON.parse((await run("sessions", ["sessions", "--json"], { show: false })).stdout);
const byId = (list, id) => list.sessions.find((s) => s.id === id);

try {
  // 1. Seed the original session with a real turn.
  const seed = await run("seed",
    ["chat", "--json", "--yes", "--title", "Original plan", "--default",
     "plan the parser rewrite"]);
  const originalId = JSON.parse(seed.stdout.trim().split("\n")[0]).data.id;
  const prefix = originalId.slice(0, 8);
  let list = await sessions();
  if (list.count !== 1 || byId(list, originalId).messages !== 2) {
    throw new Error("seed wrong: " + JSON.stringify(list));
  }

  // 2. Preview by prefix: action fork, nothing contacted,
  //    no fork created, derived title withheld.
  const beforePreview = requests.length;
  const preview = await run("preview",
    ["chat", "--dry-run", "--fork", prefix, "--default", "try the other direction"]);
  if (!preview.stdout.includes("would fork") ||
      !preview.stdout.includes("original stays untouched") ||
      preview.stdout.includes("Original plan")) {
    throw new Error("preview wrong:\n" + preview.stdout);
  }
  const previewJson = JSON.parse((await run("preview-json",
    ["chat", "--dry-run", "--json", "--fork", prefix, "--default", "try the other direction"],
    { show: false })).stdout);
  if (previewJson.session.action !== "fork" ||
      previewJson.session.source_id !== originalId ||
      previewJson.session.prior_messages !== 2 ||
      previewJson.session.title !== null ||
      previewJson.session.title_source !== "fork" ||
      previewJson.stored_session !== false) {
    throw new Error("preview JSON wrong: " + JSON.stringify(previewJson.session));
  }
  if (requests.length !== beforePreview || (await sessions()).count !== 1) {
    throw new Error("preview contacted the model or created a fork");
  }
  lines.push("# (asserted: preview JSON action=fork, source + prior_messages=2,",
             "#  title null / source fork, stored_session=false, 0 requests)", "");

  // 3. A real fork turn: new session, history carried, the
  //    original byte-for-byte the same session as before.
  const turn = await run("fork",
    ["chat", "--json", "--yes", "--fork", prefix, "--default", "try the other direction"]);
  const turnLines = turn.stdout.trim().split("\n").map((l) => JSON.parse(l));
  const sessionLine = turnLines[0];
  const resultLine = turnLines[turnLines.length - 1];
  if (sessionLine.data.id === originalId ||
      sessionLine.data.forked_from !== originalId ||
      sessionLine.data.continued !== false ||
      sessionLine.data.title !== null ||
      sessionLine.data.title_source !== "fork" ||
      sessionLine.data.prior_messages !== 2 ||
      resultLine.data.forked_from !== originalId) {
    throw new Error("fork lines wrong: " + JSON.stringify(turnLines));
  }
  const sent = JSON.stringify(requests[requests.length - 1].messages);
  if (!sent.includes("plan the parser rewrite") ||
      !sent.includes("Plain reply from the mock.") ||
      !sent.includes("try the other direction")) {
    throw new Error("mock did not see history + new prompt: " + sent);
  }
  list = await sessions();
  const original = byId(list, originalId);
  const forked = byId(list, sessionLine.data.id);
  if (list.count !== 2 || original.messages !== 2 ||
      original.title !== "Original plan" || original.state !== "active" ||
      forked.title !== "Original plan (fork)" || forked.messages !== 4) {
    throw new Error("fork/original state wrong: " + JSON.stringify(list));
  }
  lines.push("# (asserted: mock received original prompt + reply + new prompt;",
             "#  original still 2 messages, fork titled 'Original plan (fork)')", "");

  // 4. --title names a second fork.
  const named = await run("named",
    ["chat", "--json", "--yes", "--fork", prefix, "--title", "Branch B",
     "--default", "another direction"]);
  const namedLine = JSON.parse(named.stdout.trim().split("\n")[0]);
  list = await sessions();
  if (namedLine.data.title !== "Branch B" ||
      namedLine.data.title_source !== "--title" ||
      byId(list, namedLine.data.id).title !== "Branch B") {
    throw new Error("named fork wrong: " + JSON.stringify(list));
  }

  // 5. Archive the original, then fork it: the fork starts
  //    active, the original stays archived.
  await run("archive", ["sessions", "archive", prefix]);
  const archivedFork = await run("archived-fork",
    ["chat", "--json", "--yes", "--fork", prefix, "--default", "revive as a branch"]);
  const archivedLine = JSON.parse(archivedFork.stdout.trim().split("\n")[0]);
  list = await sessions();
  if (byId(list, originalId).state !== "archived" ||
      byId(list, archivedLine.data.id).state !== "active" ||
      byId(list, originalId).messages !== 2) {
    throw new Error("archived fork wrong: " + JSON.stringify(list));
  }

  // 6. --fork inside the prompt is prompt text.
  await run("literal", ["chat", "--yes", "--default", "explain", "--fork", "abc"]);
  list = await sessions();
  if (!list.sessions.some((s) => s.title === "explain --fork abc")) {
    throw new Error("literal --fork title wrong: " + JSON.stringify(list));
  }

  // 7. Refusals by name, zero requests, no session stored.
  const beforeRefusals = requests.length;
  const countBefore = (await sessions()).count;
  for (const [label, args, want] of [
    ["session", ["chat", "--fork", prefix, "--session", prefix, "--default", "go"],
      "--fork contradicts --session/--continue"],
    ["continue", ["chat", "--fork", prefix, "--continue", "--default", "go"],
      "--fork contradicts --session/--continue"],
    ["worktree", ["chat", "--fork", prefix, "--worktree", "feat", "--default", "go"],
      "--fork contradicts --worktree"],
    ["cwd", ["chat", "--fork", prefix, "--cwd", ".", "--default", "go"],
      "--fork contradicts --cwd"],
    ["no-save", ["chat", "--fork", prefix, "--no-save", "--default", "go"],
      "--fork contradicts --no-save"],
    ["dup", ["chat", "--fork", prefix, "--fork", prefix, "--default", "go"],
      "--fork given twice"],
    ["unknown", ["chat", "--fork", "zzzzzzzz", "--default", "go"],
      "no session matches"],
  ]) {
    const r = await run(label, args, { expectFail: true });
    if (!r.stderr.includes(want)) throw new Error(`${label} refusal wrong: ${r.stderr}`);
    if (r.stdout !== "") throw new Error(`${label} printed to stdout: ${r.stdout}`);
  }
  if (requests.length !== beforeRefusals) throw new Error("a refusal contacted the model");
  if ((await sessions()).count !== countBefore) throw new Error("a refusal stored a session");
} finally {
  server.close();
}

lines.push("# asserted: preview forked nothing with 0 requests; the fork turn",
           "# carried history into a new '(fork)' session, original untouched;",
           "# --title named a fork; an archived source forked active and stayed",
           "# archived; --fork in a prompt stayed prompt text;",
           "# session/continue/worktree/cwd/no-save/duplicate/unknown refused",
           "# with zero requests and no session stored; key absent", "");

const shown = lines.join("\n")
  .replaceAll(`127.0.0.1:${port}`, "127.0.0.1:<port>")
  .replaceAll(fixture, "<fixture>")
  .replace(/[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/g, "<session-id>");
const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0d1117;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Branch a session and run in the fork (boc chat --fork)</h1>
<p>Real CLI output against a fixture config and local mock endpoint. The turn runs in a new fork carrying the original's history — the original session is never appended to.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "chat-fork.html");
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
const out = join(root, "docs", "screenshots", "chat-fork.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,5200",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/chat-fork.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
