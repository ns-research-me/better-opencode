#!/usr/bin/env node
/* Regenerate docs/screenshots/chat-file.png from REAL
 * `boc chat --dry-run --file` output against a
 * throwaway fixture (nothing contacted, nothing stored).
 * Round 369: OpenCode documents `run --file`/`-f`
 * (file(s) to attach to message). Here text files join
 * the model-facing prompt under the @path caps, image
 * content attaches as an image, everything is confined
 * to the turn root, and a missing/directory/binary/
 * duplicate file refuses before anything is stored or
 * contacted. Dry-run output names paths/kinds/sizes
 * only — file content never appears in it.
 * Usage: node scripts/screenshot-chat-file.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-chatfile-shot-"));
const home = join(fixture, "home");
const cfg = join(fixture, "cfg");
const proj = join(fixture, "proj");
mkdirSync(home, { recursive: true });
mkdirSync(join(cfg, "better-opencode"), { recursive: true });
mkdirSync(join(proj, "src"), { recursive: true });
writeFileSync(join(cfg, "better-opencode", "config.json"), JSON.stringify({
  default_model: "acme/m1",
  providers: [{ id: "acme", base_url: "https://example.invalid/v1", models: ["m1"] }],
}));
writeFileSync(join(proj, "notes.txt"), "FIXTURE-FILE-CONTENT the launch checklist\n");
writeFileSync(join(proj, "src", "main.rs"), "fn main() {}\n");
/* A real 1x1 PNG, named .txt on purpose: content decides. */
writeFileSync(join(proj, "shot.txt"), Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8Xw8AAwMCAO+ip1sAAAAASUVORK5CYII=",
  "base64"));
writeFileSync(join(proj, "blob.bin"), Buffer.from([0, 1, 2, 3]));
writeFileSync(join(fixture, "outside.txt"), "outside\n");
const env = { ...process.env, HOME: home, XDG_CONFIG_HOME: cfg, XDG_DATA_HOME: join(fixture, "data") };
const lines = [];
const assert = (cond, msg) => { if (!cond) throw new Error(msg); };
const run = (label, args, { expectFail = false, show = true, pick = null } = {}) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env, cwd: proj });
  const out = (r.stdout || "").trimEnd();
  const err = (r.stderr || "").trimEnd();
  if (!expectFail && r.status !== 0) throw new Error(`${label}: exit ${r.status}: ${err}`);
  if (expectFail && r.status === 0) throw new Error(`${label}: expected failure, got: ${out}`);
  assert(!out.includes("FIXTURE-FILE-CONTENT") && !err.includes("FIXTURE-FILE-CONTENT"),
    `${label}: file content echoed in preview`);
  if (show) {
    lines.push(`$ boc ${args.join(" ")}`);
    const text = pick ? pick(out, err) : [out, err].filter(Boolean).join("\n");
    if (text) lines.push(text);
    lines.push(`[exit ${r.status}]`, "");
  }
  return { stdout: out, stderr: err, status: r.status };
};
const keep = (needles) => (out, err) =>
  (out + "\n" + err).split("\n").filter((l) => needles.some((n) => l.includes(n))).join("\n");

const both = run("text+image",
  ["chat", "--dry-run", "--file", "notes.txt", "-f", "shot.txt", "acme", "m1", "summarize"],
  { pick: keep(["file notes.txt", "file shot.txt", "images:"]) });
assert(both.stdout.includes("file notes.txt: text included"), "text outcome line");
assert(both.stdout.includes("file shot.txt: image included"), "image outcome line");
assert(both.stdout.includes("image/png"), "image media type named");
assert(both.stdout.includes("images: 1 attached"), "image count");

const json = run("json",
  ["chat", "--dry-run", "--json", "--file=src/main.rs", "--default", "review"],
  { show: false });
const report = JSON.parse(json.stdout);
assert(report.files.length === 1 && report.files[0].path === "src/main.rs", "json files");
assert(report.files[0].kind === "text" && report.files[0].chars > 0, "json kind/chars");
assert(report.prompt.expanded_bytes > report.prompt.bytes, "expanded bytes include file");
lines.push("$ boc chat --dry-run --json --file=src/main.rs --default review",
  `files: ${JSON.stringify(report.files)}`,
  `prompt: ${report.prompt.bytes} bytes, ${report.prompt.expanded_bytes} after expansion`,
  "[exit 0]", "");

const plain = run("plain", ["chat", "--dry-run", "--json", "acme", "m1", "hello"], { show: false });
assert(!("files" in JSON.parse(plain.stdout)), "unset preview has no files key");

for (const args of [
  ["chat", "--dry-run", "--file", "missing.txt", "acme", "m1", "hello"],
  ["chat", "--dry-run", "--file", "src", "acme", "m1", "hello"],
  ["chat", "--dry-run", "--file", "blob.bin", "acme", "m1", "hello"],
  ["chat", "--dry-run", "--file", "../outside.txt", "acme", "m1", "hello"],
  ["chat", "--file", "notes.txt", "-f", "notes.txt", "acme", "m1", "hello"],
]) {
  run("refusal", args, { expectFail: true, pick: keep(["Error:"]) });
}

const el = run("experiential",
  ["chat", "--dry-run", "--file", "notes.txt",
    "experiential-labs", "deepseek-v4.1-flash-1214-uncensored:free", "summarize"],
  { pick: keep(["provider:", "file notes.txt"]) });
assert(el.stdout.includes("experiential-labs/deepseek-v4.1-flash-1214-uncensored:free"),
  "exact EL identity");

const help = run("help", ["help", "chat"], { show: false });
assert(help.stdout.includes("[--file <path>] attach a file (also -f"), "help names flag");
const completions = run("completions", ["completions", "bash"], { show: false });
assert(completions.stdout.includes("--file"), "completions carry flag");
assert(!existsSync(join(cfg, "better-opencode", "sessions.db")), "dry-run created sessions.db");

const shown = lines.join("\n").trim().split(fixture).join("<fixture>");
for (const needle of ["file notes.txt: text included", "file shot.txt: image included",
  "no such file in the project", "directory cannot attach", "binary or non-UTF-8",
  "escapes the turn root", "same path twice"]) {
  if (!shown.includes(needle)) throw new Error(`output missing ${needle} -- refusing to render`);
}
const esc = (t) => t.replace(/&/g, "&amp;").replace(/</g, "&lt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Attach files to a turn (boc chat --file)</h1>
<p>Real CLI dry-run output against a throwaway fixture (round 369, OpenCode run --file). Text joins the model-facing prompt under the @path caps, image content attaches as an image whatever the file name, paths stay inside the turn root, and missing/directory/binary/duplicate files refuse before anything is stored or contacted. Preview output names paths, kinds and sizes only — never file content.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "chat-file.html");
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
const out = join(root, "docs", "screenshots", "chat-file.png");
execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1500",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page],
  { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/chat-file.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
