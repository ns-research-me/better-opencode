#!/usr/bin/env node
/* Regenerate docs/screenshots/prompt-file.png from REAL `boc chat`
 * output against a throwaway fixture (XDG_CONFIG_HOME + a local
 * mock OpenAI-compatible endpoint; the developer's real
 * config/keyring are never used).
 * Round 59: the prompt could only come from argv — long or
 * multi-line prompts needed shell quoting, hit argv limits, and
 * sat in the process list. `boc chat --prompt-file <path|->`
 * reads the whole prompt from a file or stdin instead: prompt
 * words beside it are refused (never concatenated or dropped),
 * the content is verbatim (flag-looking words, @mentions and
 * slash commands expand exactly as typed), UTF-8 / 1 MiB /
 * non-empty are validated before anything runs, and a stdin
 * prompt warns that a permission ask will read EOF and deny.
 * This script asserts: a multi-line file prompt reaches the
 * model verbatim with its @mention expanded and the session
 * line reporting prompt_source/prompt_bytes; a stdin prompt
 * continues the session with the EOF warning on stderr;
 * words-beside-file, missing-file and empty-stdin refusals
 * contact nothing and emit no JSON.
 * Usage: node scripts/screenshot-prompt-file.mjs */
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
const fixture = mkdtempSync(join(tmpdir(), "boc-prompt-file-shot-"));
const project = join(fixture, "project");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(project, { recursive: true });
mkdirSync(configDir, { recursive: true });
writeFileSync(join(project, "notes.txt"), "the launch code is ORCHID-7\n");
const taskPrompt = "Read @notes.txt and tell me the code.\n" +
  "Also explain --yes and --prompt-file\n" +
  "in exactly two lines.";
writeFileSync(join(project, "task.md"), taskPrompt + "\n");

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
    const reply = requests.length === 1
      ? "The launch code is ORCHID-7."
      : "Continued from stdin.";
    res.writeHead(200, { "content-type": "text/event-stream" });
    res.end(
      chunk({ role: "assistant", content: "" }, null) +
      chunk({ content: reply }, null) +
      chunk({}, "stop") + usage + "data: [DONE]\n\n",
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
  ACME_API_KEY: "fixture-key-never-shown",
};
delete env.BOC_UPDATE_URL; delete env.BOC_ENABLE_PROJECT_HOOKS;
const lines = [];
const run = async (label, args, { expectFail = false, input = undefined, showInput = undefined } = {}) => {
  const child = execFileAsync(boc, args, { env, encoding: "utf8", cwd: project, timeout: 30000 });
  if (input !== undefined) child.child.stdin.end(input);
  const r = await child
    .then(({ stdout, stderr }) => ({ stdout, stderr, status: 0 }))
    .catch((e) => ({ stdout: e.stdout || "", stderr: e.stderr || "", status: e.code ?? 1 }));
  if ((r.stdout + r.stderr).includes("fixture-key-never-shown")) {
    throw new Error(`${label} leaked the API key`);
  }
  lines.push(`$ boc ${args.join(" ")}${showInput ? `  <<< ${JSON.stringify(showInput)}` : ""}`);
  if (r.stdout.trim()) lines.push("# stdout:", r.stdout.trim());
  if (r.stderr.trim()) lines.push("# stderr:", r.stderr.trim());
  lines.push(`[exit ${r.status}]`, "");
  if (!expectFail && r.status !== 0) throw new Error(`${label}: exit ${r.status}: ${r.stderr}`);
  if (expectFail && r.status === 0) throw new Error(`${label}: expected failure`);
  return r;
};
const parseJsonl = (label, stdout) => stdout.trim().split("\n").map((line) => {
  try { return JSON.parse(line); }
  catch { throw new Error(`${label}: stdout line is not JSON: ${line}`); }
});
const sentText = (i) => requests[i].messages.map((m) =>
  typeof m.content === "string" ? m.content : JSON.stringify(m.content)).join("\n");

try {
  lines.push("# task.md:", taskPrompt, "");
  // Turn 1: multi-line file prompt, verbatim + @mention expanded.
  const first = await run("file",
    ["chat", "--json", "--yes", "--default", "--prompt-file", "task.md"]);
  const events = parseJsonl("file", first.stdout);
  const session = events[0].data;
  if (session.prompt_source !== "file" ||
      session.prompt_bytes !== Buffer.byteLength(taskPrompt)) {
    throw new Error("file session line wrong: " + JSON.stringify(session));
  }
  if (!first.stderr.includes(`[prompt: ${Buffer.byteLength(taskPrompt)} bytes from --prompt-file task.md]`)) {
    throw new Error("file prompt line missing on stderr: " + first.stderr);
  }
  const sent = sentText(0);
  if (!sent.includes("Also explain --yes and --prompt-file\nin exactly two lines.")) {
    throw new Error("file prompt did not reach the model verbatim:\n" + sent);
  }
  if (!sent.includes("ORCHID-7")) throw new Error("@mention in file prompt not expanded");
  if (events.at(-1).data.ok !== true) throw new Error("file turn not ok");

  // Turn 2: stdin prompt continues the session; EOF warning shown.
  const stdinPrompt = "and again, from stdin\nsecond line";
  const second = await run("stdin",
    ["chat", "--json", "--session", session.id, "--default", "--prompt-file", "-"],
    { input: stdinPrompt + "\n", showInput: stdinPrompt + "\\n" });
  const secondEvents = parseJsonl("stdin", second.stdout);
  if (secondEvents[0].data.prompt_source !== "stdin" ||
      secondEvents[0].data.prompt_bytes !== Buffer.byteLength(stdinPrompt) ||
      secondEvents[0].data.continued !== true) {
    throw new Error("stdin session line wrong: " + JSON.stringify(secondEvents[0]));
  }
  if (!second.stderr.includes("permission ask this turn will read EOF and deny")) {
    throw new Error("stdin EOF warning missing: " + second.stderr);
  }
  if (!sentText(1).includes(stdinPrompt)) {
    throw new Error("stdin prompt did not reach the model verbatim");
  }

  // Refusals: words beside the file, missing file, empty stdin.
  // Nothing contacted, no JSON emitted.
  const beside = await run("beside",
    ["chat", "--json", "--default", "--prompt-file", "task.md", "extra"],
    { expectFail: true });
  if (beside.stdout.trim() !== "" ||
      !beside.stderr.includes('unexpected prompt word "extra" beside --prompt-file')) {
    throw new Error("beside refusal wrong: " + beside.stdout + beside.stderr);
  }
  const missing = await run("missing",
    ["chat", "--json", "--default", "--prompt-file", "nope.md"],
    { expectFail: true });
  if (missing.stdout.trim() !== "" ||
      !missing.stderr.includes("reading --prompt-file nope.md")) {
    throw new Error("missing refusal wrong: " + missing.stdout + missing.stderr);
  }
  const empty = await run("empty",
    ["chat", "--json", "--default", "--prompt-file", "-"],
    { expectFail: true, input: "\n", showInput: "\\n" });
  if (empty.stdout.trim() !== "" ||
      !empty.stderr.includes("prompt from stdin is empty")) {
    throw new Error("empty refusal wrong: " + empty.stdout + empty.stderr);
  }
  if (requests.length !== 2) throw new Error(`expected 2 requests, got ${requests.length}`);
} finally {
  server.close();
}

lines.push("# asserted: file prompt verbatim (flag words intact) with",
           "# @mention expanded, session line prompt_source/prompt_bytes;",
           "# stdin prompt continues the session with the EOF warning;",
           "# words-beside-file / missing / empty refused, zero extra requests", "");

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
</style><main><h1>Prompt from a file or stdin (boc chat --prompt-file)</h1>
<p>Real CLI output against a fixture config and local mock endpoint. The multi-line file prompt reaches the model verbatim (flag-looking words intact, @mention expanded); a stdin prompt continues the session and warns that a permission ask will read EOF and deny; prompt words beside the file, a missing file and empty stdin are refused before anything runs.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "prompt-file.html");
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
const out = join(root, "docs", "screenshots", "prompt-file.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1750",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/prompt-file.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
