#!/usr/bin/env node
/* Regenerate docs/screenshots/chat-fork-upto.png from REAL
 * `boc` output against a throwaway fixture (XDG_CONFIG_HOME
 * + a local mock OpenAI-compatible endpoint; the developer's
 * real config/keyring are never used).
 * Round 73: `boc chat --fork <id> --upto <n>` branches from
 * an earlier point — the fork carries only the source's
 * first n messages and the turn runs there — instead of
 * `boc sessions fork --upto <n>` plus `--session <new-id>`
 * plumbing. A truncated fork starts with an empty task
 * list; past-the-end and tool-call-stranding boundaries
 * refuse by name before anything runs; --upto without
 * --fork refuses. --dry-run previews kept/source/dropped
 * and creates nothing; the --json lines report fork_upto.
 * CLI-only.
 * This script asserts: a seeded two-turn session (4
 * messages); the preview (kept 2 of 4, dropped 2, 0
 * requests, no new session); a real --json --upto 2 turn
 * (fork_upto on both lines, the mock saw the first turn
 * and the new prompt but NOT the second turn, original
 * still 4 messages); --upto 0 (empty branch); --upto
 * inside a prompt stays prompt text; without-fork /
 * past-the-end / duplicate / non-numeric refusals with
 * zero requests and no session stored; key absent.
 * Usage: node scripts/screenshot-chat-fork-upto.mjs */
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
const fixture = mkdtempSync(join(tmpdir(), "boc-upto-shot-"));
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
  // 1. Seed a two-turn session: 4 messages.
  const seed = await run("seed",
    ["chat", "--json", "--yes", "--title", "Original plan", "--default",
     "plan the parser rewrite"]);
  const originalId = JSON.parse(seed.stdout.trim().split("\n")[0]).data.id;
  const prefix = originalId.slice(0, 8);
  await run("seed-2",
    ["chat", "--yes", "--session", prefix, "--default",
     "now add the caching layer"]);
  let list = await sessions();
  if (list.count !== 1 || byId(list, originalId).messages !== 4) {
    throw new Error("seed wrong: " + JSON.stringify(list));
  }

  // 2. Preview --upto 2: kept/dropped counts, nothing
  //    contacted, no fork created, derived title withheld.
  const beforePreview = requests.length;
  const preview = await run("preview",
    ["chat", "--dry-run", "--fork", prefix, "--upto", "2", "--default",
     "branch before caching"]);
  if (!preview.stdout.includes("2 prior message(s) of 4") ||
      !preview.stdout.includes("2 later message(s) dropped") ||
      preview.stdout.includes("Original plan")) {
    throw new Error("preview wrong:\n" + preview.stdout);
  }
  const previewJson = JSON.parse((await run("preview-json",
    ["chat", "--dry-run", "--json", "--fork", prefix, "--upto", "2",
     "--default", "branch before caching"], { show: false })).stdout);
  if (previewJson.session.action !== "fork" ||
      previewJson.session.fork_upto !== 2 ||
      previewJson.session.prior_messages !== 2 ||
      previewJson.session.source_messages !== 4 ||
      previewJson.session.dropped_messages !== 2 ||
      previewJson.stored_session !== false) {
    throw new Error("preview JSON wrong: " + JSON.stringify(previewJson.session));
  }
  if (requests.length !== beforePreview || (await sessions()).count !== 1) {
    throw new Error("preview contacted the model or created a fork");
  }
  lines.push("# (asserted: preview JSON fork_upto=2, prior=2, source=4,",
             "#  dropped=2, stored_session=false, 0 requests)", "");

  // 3. A real --upto 2 turn: the mock sees turn one + the
  //    new prompt, never the caching turn; original intact.
  const turn = await run("upto",
    ["chat", "--json", "--yes", "--fork", prefix, "--upto", "2",
     "--default", "branch before caching"]);
  const turnLines = turn.stdout.trim().split("\n").map((l) => JSON.parse(l));
  const sessionLine = turnLines[0];
  const resultLine = turnLines[turnLines.length - 1];
  if (sessionLine.data.id === originalId ||
      sessionLine.data.forked_from !== originalId ||
      sessionLine.data.fork_upto !== 2 ||
      sessionLine.data.prior_messages !== 2 ||
      resultLine.data.fork_upto !== 2) {
    throw new Error("upto lines wrong: " + JSON.stringify(turnLines));
  }
  const sent = JSON.stringify(requests[requests.length - 1].messages);
  if (!sent.includes("plan the parser rewrite") ||
      !sent.includes("branch before caching") ||
      sent.includes("caching layer")) {
    throw new Error("mock saw the wrong history: " + sent);
  }
  list = await sessions();
  if (list.count !== 2 || byId(list, originalId).messages !== 4 ||
      byId(list, sessionLine.data.id).messages !== 4 ||
      byId(list, sessionLine.data.id).title !== "Original plan (fork)") {
    throw new Error("fork/original state wrong: " + JSON.stringify(list));
  }
  lines.push("# (asserted: mock received turn one + new prompt, NOT the",
             "#  caching turn; original still 4 messages)", "");

  // 4. --upto 0: an empty branch at the source's binding.
  const empty = await run("empty",
    ["chat", "--json", "--yes", "--fork", prefix, "--upto", "0",
     "--default", "start over from here"]);
  const emptyLine = JSON.parse(empty.stdout.trim().split("\n")[0]);
  list = await sessions();
  if (emptyLine.data.fork_upto !== 0 ||
      emptyLine.data.prior_messages !== 0 ||
      byId(list, emptyLine.data.id).messages !== 2 ||
      byId(list, originalId).messages !== 4) {
    throw new Error("empty branch wrong: " + JSON.stringify(list));
  }

  // 5. --upto inside the prompt is prompt text.
  await run("literal", ["chat", "--yes", "--default", "explain", "--upto", "2"]);
  list = await sessions();
  if (!list.sessions.some((s) => s.title === "explain --upto 2")) {
    throw new Error("literal --upto title wrong: " + JSON.stringify(list));
  }

  // 6. Refusals by name, zero requests, no session stored.
  const beforeRefusals = requests.length;
  const countBefore = (await sessions()).count;
  for (const [label, args, want] of [
    ["no-fork", ["chat", "--upto", "2", "--default", "go"],
      "--upto only applies with --fork"],
    ["past-end", ["chat", "--fork", prefix, "--upto", "99", "--default", "go"],
      "--upto 99 is past the end"],
    ["dup", ["chat", "--fork", prefix, "--upto", "1", "--upto", "2",
      "--default", "go"], "--upto given twice"],
    ["non-numeric", ["chat", "--fork", prefix, "--upto", "two",
      "--default", "go"], "--upto needs a message count"],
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

lines.push("# asserted: preview forked nothing with 0 requests; the --upto 2",
           "# turn carried only turn one (mock never saw the caching turn),",
           "# original untouched; --upto 0 branched empty; --upto in a prompt",
           "# stayed prompt text; without-fork/past-the-end/duplicate/",
           "# non-numeric refused with zero requests and no session stored;",
           "# key absent", "");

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
</style><main><h1>Branch from an earlier message and run there (boc chat --fork --upto)</h1>
<p>Real CLI output against a fixture config and local mock endpoint. The fork carries only the first n messages — later turns stay with the original.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "chat-fork-upto.html");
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
const out = join(root, "docs", "screenshots", "chat-fork-upto.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,5200",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/chat-fork-upto.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
