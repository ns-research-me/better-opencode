#!/usr/bin/env node
/* Regenerate docs/screenshots/chat-archived.png from REAL `boc`
 * output against a throwaway fixture (XDG_CONFIG_HOME + a local
 * mock OpenAI-compatible endpoint; the developer's real
 * config/keyring are never used).
 * Round 362: `boc chat --archived` (OpenCode `run --archived`)
 * creates the new session already archived, so a scripted/CI
 * run stays out of the active list while staying stored and
 * searchable. The stamp is the creation moment, written
 * atomically with the row, so a failed turn leaves it archived
 * too. Fresh, --worktree and --fork sessions can start
 * archived (a fork's source keeps its own state); it
 * contradicts --session/--continue (archiving an existing
 * session is its own verb) and --no-save. Continuing needs
 * `boc sessions unarchive <id>` first; --continue skips
 * archived sessions. --dry-run previews it and creates
 * nothing; --json session/result lines carry archived: true
 * only when the flag is set.
 * This script asserts: preview (text + JSON) names it with 0
 * requests and no sessions.db, unset preview has no archived
 * key; a real --json turn reports archived on both lines and
 * stores archived_at == created_at, listed by
 * `sessions --archived` and found by search; --continue skips
 * it and --session refuses it until unarchived, then
 * continuing works; an archived fork copies history, leaves
 * the source archived; a plain turn stays active with no
 * archived field; duplicate/value/session/continue/no-save
 * refusals contact nothing, store nothing, and never echo
 * the junk value; key absent.
 * Usage: node scripts/screenshot-chat-archived.mjs */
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
/* Always build first: a stale binary would screenshot the
 * previous round's behaviour. */
const cargo = process.env.CARGO || join(homedir(), ".cargo", "bin", "cargo");
execFileSync(existsSync(cargo) ? cargo : "cargo", ["build", "-p", "boc-cli"],
  { cwd: root, stdio: "inherit" });
const fixture = mkdtempSync(join(tmpdir(), "boc-archived-shot-"));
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
const run = async (label, args, { expectFail = false, show = true, stdoutLines = null } = {}) => {
  const r = await execFileAsync(boc, args, { env, encoding: "utf8", cwd: project, timeout: 60000 })
    .then(({ stdout, stderr }) => ({ stdout, stderr, status: 0 }))
    .catch((e) => ({ stdout: e.stdout || "", stderr: e.stderr || "", status: e.code ?? 1 }));
  if ((r.stdout + r.stderr).includes("fixture-key-never-shown")) {
    throw new Error(`${label} leaked the API key`);
  }
  if (show) {
    lines.push(`$ boc ${args.join(" ")}`);
    const shownStdout = stdoutLines
      ? r.stdout.split("\n").filter((l) => stdoutLines.some((p) => l.startsWith(p))).join("\n")
      : r.stdout.trim();
    if (shownStdout.trim()) {
      lines.push(stdoutLines ? "# stdout (session lines):" : "# stdout:", shownStdout.trim());
    }
    if (r.stderr.trim()) lines.push("# stderr:", r.stderr.trim());
    lines.push(`[exit ${r.status}]`, "");
  }
  if (!expectFail && r.status !== 0) throw new Error(`${label}: exit ${r.status}: ${r.stderr}`);
  if (expectFail && r.status === 0) throw new Error(`${label}: expected failure`);
  return r;
};
const dbExists = () => existsSync(join(configDir, "sessions.db"));
const sessions = async (extra = []) =>
  JSON.parse((await run("sessions", ["sessions", ...extra, "--json"], { show: false })).stdout);

try {
  // 1. Preview: archived named, nothing contacted or stored;
  //    unset preview carries no archived key.
  const preview = await run("preview",
    ["chat", "--dry-run", "--archived", "--title", "Nightly CI run", "--default", "check the parser"],
    { stdoutLines: ["session:", "session state:"] });
  if (!preview.stdout.includes("session state: created archived (--archived)")) {
    throw new Error("preview did not name archived state:\n" + preview.stdout);
  }
  const previewJson = JSON.parse((await run("preview-json",
    ["chat", "--dry-run", "--json", "--archived", "--default", "hi"], { show: false })).stdout);
  if (previewJson.session.action !== "create" || previewJson.session.archived !== true) {
    throw new Error("preview JSON archived wrong: " + JSON.stringify(previewJson.session));
  }
  const unset = JSON.parse((await run("preview-unset",
    ["chat", "--dry-run", "--json", "--default", "hi"], { show: false })).stdout);
  if ("archived" in unset.session) {
    throw new Error("unset preview gained an archived key: " + JSON.stringify(unset.session));
  }
  if (requests.length !== 0 || dbExists()) {
    throw new Error("preview contacted the model or created sessions.db");
  }
  lines.push("# (asserted: JSON preview session.archived true, unset preview",
             "#  has no archived key, 0 requests, no sessions.db)", "");

  // 2. A real archived turn: both JSON lines say archived,
  //    the stored stamp is the creation moment, and the
  //    session lists/searches as archived.
  const turn = await run("turn",
    ["chat", "--json", "--yes", "--archived", "--title", "Nightly CI run", "--default", "check the parser"],
    { stdoutLines: [] });
  const events = turn.stdout.trim().split("\n").map((l) => JSON.parse(l));
  const sessionLine = events.find((e) => e.type === "session");
  const resultLine = events.find((e) => e.type === "result");
  if (sessionLine.data.archived !== true || resultLine.data.archived !== true ||
      resultLine.data.ok !== true) {
    throw new Error("json lines archived wrong: " + turn.stdout);
  }
  if (!turn.stderr.includes("was created archived (--archived)") ||
      !turn.stderr.includes("saved archived")) {
    throw new Error("stderr did not name archived state: " + turn.stderr);
  }
  const id = sessionLine.data.id;
  let list = await sessions(["--archived"]);
  const stored = list.sessions.find((s) => s.id === id);
  if (!stored || stored.archived !== true || stored.state !== "archived" ||
      stored.archived_at_ms !== stored.created_at_ms) {
    throw new Error("stored archived session wrong: " + JSON.stringify(list));
  }
  await run("list-archived", ["sessions", "--archived"]);
  const search = await run("search", ["sessions", "search", "Nightly CI"], { show: false });
  if (!search.stdout.includes("Nightly CI run") || !search.stdout.includes("[archived]")) {
    throw new Error("search did not flag the archived session: " + search.stdout);
  }
  lines.push("# (asserted: --json session+result archived: true,",
             "#  archived_at_ms == created_at_ms, search flags [archived])", "");

  // 3. It cannot be continued while archived: --continue
  //    skips it (nothing else is bound here) and --session
  //    refuses it by name. Neither contacts the model.
  const beforeSkip = requests.length;
  const cont = await run("continue-skip",
    ["chat", "--yes", "--continue", "--default", "and again"], { expectFail: true });
  if (!cont.stderr.includes("no active session")) {
    throw new Error("--continue did not skip the archived session: " + cont.stderr);
  }
  const named = await run("session-refused",
    ["chat", "--yes", "--session", id, "--default", "and again"],
    { expectFail: true, show: false });
  if (!named.stderr.includes("is archived") || !named.stderr.includes("unarchive")) {
    throw new Error("--session refusal wrong: " + named.stderr);
  }
  if (requests.length !== beforeSkip) throw new Error("a refusal contacted the model");
  lines.push("# (asserted: --session <id> also refuses it as archived,",
             "#  naming `boc sessions unarchive <id>`; 0 requests)", "");

  // 4. An archived fork: branch archived, source untouched.
  const fork = await run("fork",
    ["chat", "--json", "--yes", "--archived", "--fork", id, "--default", "try the other direction"],
    { stdoutLines: [] });
  const forkEvents = fork.stdout.trim().split("\n").map((l) => JSON.parse(l));
  const forkLine = forkEvents.find((e) => e.type === "session");
  if (forkLine.data.archived !== true || forkLine.data.forked_from !== id) {
    throw new Error("fork line wrong: " + fork.stdout);
  }
  list = await sessions();
  const branch = list.sessions.find((s) => s.id === forkLine.data.id);
  const source = list.sessions.find((s) => s.id === id);
  if (!branch || branch.archived !== true || !source || source.archived !== true) {
    throw new Error("archived fork/source wrong: " + JSON.stringify(list));
  }

  // 5. Unarchive is the explicit way back; then it continues.
  await run("unarchive", ["sessions", "unarchive", id]);
  const resumed = await run("resumed",
    ["chat", "--yes", "--session", id, "--default", "and again"], { stdoutLines: [] });
  if (!resumed.stderr.includes("continued")) {
    throw new Error("resumed turn wrong: " + resumed.stderr);
  }

  // 6. A plain turn stays active, with no archived field.
  const plain = await run("plain",
    ["chat", "--json", "--yes", "--default", "an ordinary question"], { show: false });
  const plainEvents = plain.stdout.trim().split("\n").map((l) => JSON.parse(l));
  if (plainEvents.some((e) => e.data && typeof e.data === "object" && "archived" in e.data)) {
    throw new Error("plain turn gained an archived field: " + plain.stdout);
  }
  list = await sessions();
  if (!list.sessions.some((s) => s.title === "an ordinary question" && s.archived === false)) {
    throw new Error("plain session not active: " + JSON.stringify(list));
  }
  lines.push("# (asserted: plain turn active, no archived field on its",
             "#  --json lines — unset output unchanged)", "");

  // 7. Refusals by name, zero requests, nothing stored, the
  //    junk value never echoed.
  const beforeRefusals = requests.length;
  const countBefore = (await sessions()).count;
  for (const [label, args, want] of [
    ["dup", ["chat", "--archived", "--archived", "--default", "go"],
      "--archived given twice"],
    ["value", ["chat", "--archived=SECRETJUNK", "--default", "go"],
      "--archived takes no value"],
    ["session", ["chat", "--archived", "--session", "abc", "--default", "go"],
      "--archived contradicts --session/--continue"],
    ["continue", ["chat", "--archived", "--continue", "--default", "go"],
      "--archived contradicts --session/--continue"],
    ["no-save", ["chat", "--archived", "--no-save", "--default", "go"],
      "--archived contradicts --no-save"],
  ]) {
    const r = await run(label, args, { expectFail: true, show: label === "value" || label === "no-save" });
    if (!r.stderr.includes(want)) throw new Error(`${label} refusal wrong: ${r.stderr}`);
    if (r.stderr.includes("SECRETJUNK")) throw new Error(`${label} echoed the junk value`);
    if (r.stdout !== "") throw new Error(`${label} printed to stdout: ${r.stdout}`);
  }
  if (requests.length !== beforeRefusals) throw new Error("a refusal contacted the model");
  if ((await sessions()).count !== countBefore) throw new Error("a refusal stored a session");
} finally {
  server.close();
}

lines.push("# asserted: preview named archived with 0 requests and no",
           "# sessions.db; the real turn stored archived_at == created_at,",
           "# listed/searched as archived, skipped by --continue and",
           "# refused by --session until unarchived, then continued;",
           "# the archived fork left its source archived; a plain turn",
           "# stayed active with no archived field; duplicate/value/",
           "# session/continue/no-save refused with zero requests,",
           "# nothing stored, junk un-echoed; key absent", "");

const shown = lines.join("\n")
  .replaceAll(`127.0.0.1:${port}`, "127.0.0.1:<port>")
  .replaceAll(fixture, "<fixture>")
  .replaceAll("SECRETJUNK", "<junk>")
  .replace(/[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/g, "<session-id>");
const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Create the session already archived (boc chat --archived)</h1>
<p>Real CLI output against a fixture config and local mock endpoint (round 362, OpenCode run --archived). Scripted runs stay out of the active list, stay stored and searchable, and need an explicit unarchive before they can be continued.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "chat-archived.html");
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
const out = join(root, "docs", "screenshots", "chat-archived.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,2550",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/chat-archived.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
