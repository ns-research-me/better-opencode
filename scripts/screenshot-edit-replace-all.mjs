/* Regenerate docs/screenshots/edit-replace-all.png
 * from REAL `boc` output against a throwaway
 * fixture (XDG_CONFIG_HOME + a local mock
 * OpenAI-compatible endpoint; the developer's
 * real config/sessions are never read or
 * written). Round 348: OpenCode `edit`
 * `replaceAll` + `filePath`/`oldString`/
 * `newString` spellings on `edit_file` (and
 * `filePath` on `write_file`) — the mock model
 * first tries a default edit whose old text
 * occurs 3 times and the real tool refuses
 * naming the replaceAll route, then calls with
 * replaceAll:true and the real tool replaces
 * every occurrence and reports the count; the
 * mock echoes each tool result so both are
 * visible in CLI stdout. `boc permissions
 * check edit src/notes.txt` names the existing
 * edit gate. Nothing external is contacted;
 * the only server is the local fixture mock.
 * Usage: node scripts/screenshot-edit-replace-all.mjs */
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
if (!existsSync(boc)) {
  const cargo = join(homedir(), ".cargo", "bin", "cargo");
  execFileSync(existsSync(cargo) ? cargo : "cargo", ["build", "-p", "boc-cli"],
    { cwd: root, stdio: "inherit" });
}

const fixture = mkdtempSync(join(tmpdir(), "boc-edit-replace-all-shot-"));
const repo = join(fixture, "parser");
const configDir = join(fixture, "config", "better-opencode");
mkdirSync(join(repo, "src"), { recursive: true });
mkdirSync(configDir, { recursive: true });
writeFileSync(join(repo, "src", "notes.txt"),
  "cat one\ncat two\ncat three\n");

const requests = [];
const server = createServer((req, res) => {
  let body = "";
  req.on("data", (chunk) => { body += chunk; });
  req.on("end", () => {
    const parsed = JSON.parse(body || "{}");
    requests.push(parsed);
    const chunk = (delta, finish) => "data: " + JSON.stringify({
      id: "chatcmpl-fixture", object: "chat.completion.chunk", model: "acme-1",
      choices: [{ index: 0, delta, finish_reason: finish }],
    }) + "\n\n";
    const toolResult = [...(parsed.messages || [])].reverse()
      .find((m) => m.role === "tool");
    res.writeHead(200, { "content-type": "text/event-stream" });
    if (toolResult) {
      res.end(chunk({ role: "assistant", content: "" }, null) +
        chunk({ content: "Tool result:\n" + String(toolResult.content) }, null) +
        chunk({}, "stop") + "data: [DONE]\n\n");
    } else {
      const prompt = [...(parsed.messages || [])].reverse()
        .find((m) => m.role === "user")?.content || "";
      const args = String(prompt).includes("every")
        ? { filePath: "src/notes.txt", oldString: "cat",
            newString: "dog", replaceAll: true }
        : { filePath: "src/notes.txt", oldString: "cat",
            newString: "dog" };
      res.end(chunk({ role: "assistant", content: "" }, null) +
        chunk({ tool_calls: [{ index: 0, id: "call_read", type: "function",
          function: { name: "edit_file",
            arguments: JSON.stringify(args) } }] }, null) +
        chunk({}, "tool_calls") + "data: [DONE]\n\n");
    }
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
  ACME_API_KEY: "fixture-key-not-real",
};
delete env.OPENCODE_CONFIG; delete env.OPENCODE_CONFIG_DIR;
const run = async (args) => {
  const r = await execFileAsync(boc, args,
    { env, encoding: "utf8", cwd: repo, timeout: 60000 })
    .then(({ stdout, stderr }) => ({ stdout, stderr, status: 0 }))
    .catch((e) => ({ stdout: e.stdout || "", stderr: e.stderr || "", status: e.code ?? 1 }));
  if (r.status !== 0) throw new Error(`boc ${args.join(" ")}: ${r.stderr}`);
  return r;
};

const lines = [];
try {
  const chat = await run(["chat", "--yes", "--no-save", "--tools", "edit_file",
    "--default", "rename the animal"]);
  const toolLine = chat.stderr.split("\n")
    .filter((line) => line.startsWith("[tool")).join("\n");
  lines.push("$ boc chat --yes --no-save --tools edit_file --default \"rename the animal\"   # mock model calls edit_file {filePath:\"src/notes.txt\", oldString:\"cat\", newString:\"dog\"} (no replaceAll)",
    toolLine, chat.stdout.trimEnd(), "");
  const whole = await run(["chat", "--yes", "--no-save", "--tools", "edit_file",
    "--default", "rename every animal"]);
  lines.push("$ boc chat --yes --no-save --tools edit_file --default \"rename every animal\"   # same call plus replaceAll:true",
    whole.stdout.trimEnd(), "");
  const offered = (requests[0]?.tools || []).map((t) => t.function?.name);
  if (JSON.stringify(offered) !== JSON.stringify(["edit_file"])) {
    throw new Error("wire tools wrong: " + offered.join(","));
  }
  const perm = await run(["permissions", "check", "edit", "src/notes.txt"]);
  lines.push("$ boc permissions check edit src/notes.txt   # replaceAll checks the existing edit gate, path as resource",
    (perm.stderr + perm.stdout).trimEnd(), "");
} finally {
  server.close();
}

const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of [
  "[tool] edit_file",
  "old_text occurs 3 times in src/notes.txt",
  "set replaceAll to replace every occurrence",
  "edited src/notes.txt (replaced 3 occurrences)",
  "ask \u2014 rule: ask edit [default]",
]) {
  if (!shown.includes(needle)) {
    console.error(`output is missing ${JSON.stringify(needle)} -- refusing to render`);
    console.error(shown);
    process.exit(1);
  }
}
if (shown.includes("cat one") ||
    shown.includes("fixture-key-not-real") || shown.includes(fixture)) {
  console.error("fixture path or key echoed -- refusing to render");
  process.exit(1);
}

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Edit tool replaceAll (edit_file)</h1>
<p>Real CLI output against a throwaway fixture with a local mock provider (round 348): edit_file accepts OpenCode's filePath/oldString/newString spellings and replaceAll. Without replaceAll the old text must occur exactly once — here "cat" occurs 3 times, so the real tool refuses and names the replaceAll route, changing nothing. With replaceAll:true every exact occurrence is replaced and the count is reported. The new text must differ from the old, conflicting spellings and junk replaceAll refuse by argument name, and matching stays exact (no fuzzy replacers) under the existing edit permission gate with the path as resource. Nothing external was contacted or stored.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "edit-replace-all.html");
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

const out = join(root, "docs", "screenshots", "edit-replace-all.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"),
  "--window-size=1280,760",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/edit-replace-all.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
