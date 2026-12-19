#!/usr/bin/env node
/* Regenerate docs/screenshots/chat-title.png from REAL `boc`
 * output against a throwaway fixture (XDG_CONFIG_HOME + a local
 * mock OpenAI-compatible endpoint; the developer's real
 * config/keyring are never used).
 * Round 71: a headless turn's session was titled with the
 * prompt's first 60 characters (or the worktree name), so a
 * scripted run was hard to find again — and the prompt's
 * opening words sat in every list/search/export. Now
 * `boc chat --title <title>` names the new session up front
 * (trimmed, non-empty, <=200 chars, no control characters —
 * the rename rules), winning over prompt/worktree titles. It
 * contradicts --session/--continue (rename is its own verb)
 * and --no-save (nothing stored to name). Preview and the
 * --json session line report title + title_source; a
 * prompt-derived title's value is never echoed, only its
 * source. CLI-only; the desktop app renames in its sidebar.
 * This script asserts: the preview names the title, never
 * echoes the prompt's opening words, 0 requests, no
 * sessions.db (unnamed preview: title null, source prompt);
 * a real --json turn stores the named title (list + search
 * find it, the prompt words are not the title); continuing
 * it keeps the title; an unnamed turn keeps the old
 * prompt-derived title; a --worktree turn's --title wins
 * over the worktree name; --title inside a prompt stays
 * prompt text; session/continue/no-save/duplicate/blank/
 * control/over-long refusals contact nothing; key absent.
 * Usage: node scripts/screenshot-chat-title.mjs */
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
const fixture = mkdtempSync(join(tmpdir(), "boc-title-shot-"));
const project = join(fixture, "project");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(project, { recursive: true });
mkdirSync(configDir, { recursive: true });
writeFileSync(join(project, "notes.txt"), "fixture notes\n");
/* A real git repo so the --worktree turn below is real. */
const git = (...a) => execFileSync("git", a, { cwd: project, encoding: "utf8" });
git("init", "-q");
git("config", "user.email", "fixture@example.invalid");
git("config", "user.name", "Fixture");
git("add", "-A");
git("commit", "-qm", "fixture");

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
const dbExists = () => existsSync(join(configDir, "sessions.db"));
const sessions = async () =>
  JSON.parse((await run("sessions", ["sessions", "--json"], { show: false })).stdout);
const SECRET = "SECRET-PROMPT-OPENING";

try {
  // 1. Preview: title named, prompt opening never echoed,
  //    nothing contacted, no database created.
  const preview = await run("preview",
    ["chat", "--dry-run", "--title", "Nightly parser run", "--default",
     `${SECRET} words that must not become the title`]);
  if (!preview.stdout.includes('titled "Nightly parser run" (from --title)') ||
      preview.stdout.includes(SECRET)) {
    throw new Error("preview title/prompt wrong:\n" + preview.stdout);
  }
  const previewJson = JSON.parse((await run("preview-json",
    ["chat", "--dry-run", "--json", "--title", "Nightly parser run", "--default", "hi"],
    { show: false })).stdout);
  if (previewJson.session.title !== "Nightly parser run" ||
      previewJson.session.title_source !== "--title") {
    throw new Error("preview JSON title wrong: " + JSON.stringify(previewJson.session));
  }
  const unnamed = JSON.parse((await run("preview-unnamed",
    ["chat", "--dry-run", "--json", "--default", `${SECRET} again`],
    { show: false })).stdout);
  if (unnamed.session.title !== null || unnamed.session.title_source !== "prompt" ||
      JSON.stringify(unnamed).includes(SECRET)) {
    throw new Error("unnamed preview echoed the prompt: " + JSON.stringify(unnamed.session));
  }
  if (requests.length !== 0 || dbExists()) {
    throw new Error("preview contacted the model or created sessions.db");
  }
  lines.push("# (asserted: unnamed preview title null / source prompt,",
             "#  prompt opening absent from both previews)", "");

  // 2. A real named turn: stored under the title, findable
  //    by list + search, prompt words are not the title.
  const turn = await run("turn",
    ["chat", "--json", "--yes", "--title", "Nightly parser run", "--default",
     `${SECRET} words that must not become the title`]);
  const sessionLine = JSON.parse(turn.stdout.trim().split("\n")[0]);
  if (sessionLine.data.title !== "Nightly parser run" ||
      sessionLine.data.title_source !== "--title") {
    throw new Error("session line title wrong: " + JSON.stringify(sessionLine));
  }
  let list = await sessions();
  if (list.count !== 1 || list.sessions[0].title !== "Nightly parser run") {
    throw new Error("stored title wrong: " + JSON.stringify(list));
  }
  const search = await run("search", ["sessions", "search", "Nightly parser"]);
  if (!search.stdout.includes("Nightly parser run")) {
    throw new Error("search did not find the titled session: " + search.stdout);
  }

  // 3. Continuing keeps the title; --title there refuses
  //    (asserted in the refusals below).
  const cont = await run("continue",
    ["chat", "--json", "--yes", "--continue", "--default", "and again"]);
  const contLine = JSON.parse(cont.stdout.trim().split("\n")[0]);
  if (contLine.data.id !== sessionLine.data.id ||
      contLine.data.title !== null ||
      contLine.data.title_source !== "existing session") {
    throw new Error("continue line wrong: " + JSON.stringify(contLine));
  }
  list = await sessions();
  if (list.sessions[0].title !== "Nightly parser run") {
    throw new Error("continue changed the title: " + JSON.stringify(list));
  }

  // 4. Unnamed turn: the old prompt-derived title, unchanged.
  await run("unnamed", ["chat", "--yes", "--default", "an ordinary unnamed question"]);
  list = await sessions();
  if (!list.sessions.some((s) => s.title === "an ordinary unnamed question")) {
    throw new Error("unnamed title wrong: " + JSON.stringify(list));
  }

  // 5. Worktree turn: --title wins over the worktree name.
  await run("worktree",
    ["chat", "--yes", "--worktree", "feat-x", "--title", "Worktree run, named",
     "--default", "work in isolation"]);
  list = await sessions();
  const wt = list.sessions.find((s) => s.title === "Worktree run, named");
  if (!wt || !wt.worktree_branch) {
    throw new Error("worktree title/binding wrong: " + JSON.stringify(list));
  }
  lines.push(`# (asserted: worktree session bound to branch ${wt.worktree_branch},`,
             "#  titled by --title, not the worktree name)", "");

  // 6. --title inside the prompt is prompt text.
  await run("literal", ["chat", "--yes", "--default", "explain", "--title", "T"]);
  list = await sessions();
  if (!list.sessions.some((s) => s.title === "explain --title T")) {
    throw new Error("literal --title title wrong: " + JSON.stringify(list));
  }

  // 7. Refusals by name, zero requests, empty stdout.
  const beforeRefusals = requests.length;
  const countBefore = (await sessions()).count;
  for (const [label, args, want] of [
    ["session", ["chat", "--title", "T", "--session", "abc", "--default", "go"],
      "--title contradicts --session/--continue"],
    ["continue", ["chat", "--title", "T", "--continue", "--default", "go"],
      "--title contradicts --session/--continue"],
    ["no-save", ["chat", "--title", "T", "--no-save", "--default", "go"],
      "--title contradicts --no-save"],
    ["dup", ["chat", "--title", "A", "--title", "B", "--default", "go"],
      "--title given twice"],
    ["blank", ["chat", "--title", "   ", "--default", "go"],
      "must not be empty"],
    ["control", ["chat", "--title", "two\nlines", "--default", "go"],
      "control characters"],
    ["long", ["chat", "--title", "x".repeat(201), "--default", "go"],
      "limit is 200"],
  ]) {
    const r = await run(label, args, { expectFail: true, show: label !== "long" });
    if (!r.stderr.includes(want)) throw new Error(`${label} refusal wrong: ${r.stderr}`);
    if (r.stdout !== "") throw new Error(`${label} printed to stdout: ${r.stdout}`);
  }
  lines.push("$ boc chat --title <201 chars> --default go",
             "# stderr: --title: session title is 201 characters; the limit is 200 …",
             "[exit 1]", "");
  if (requests.length !== beforeRefusals) throw new Error("a refusal contacted the model");
  if ((await sessions()).count !== countBefore) throw new Error("a refusal stored a session");
} finally {
  server.close();
}

lines.push("# asserted: preview named the title with 0 requests and no",
           "# sessions.db, prompt opening never echoed; the named turn is",
           "# listed/searched by its title; continuing kept it; unnamed",
           "# kept the prompt-derived title; --title beat the worktree",
           "# name; --title in a prompt stayed prompt text;",
           "# session/continue/no-save/duplicate/blank/control/long",
           "# refused with zero requests and no session stored; key absent", "");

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
</style><main><h1>Name the session up front (boc chat --title)</h1>
<p>Real CLI output against a fixture config and local mock endpoint. The session is stored under the given title — the prompt's opening words never become the title, and are never echoed by the preview.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "chat-title.html");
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
const out = join(root, "docs", "screenshots", "chat-title.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,4450",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/chat-title.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
