#!/usr/bin/env node
/* Regenerate docs/screenshots/webfetch-format.png
 * from REAL `boc` output against a throwaway
 * local fixture page (the developer's real
 * config/sessions are never read or written).
 * Round 350: OpenCode `webfetch` `format`
 * (markdown/text/html) and `timeout` (seconds,
 * max 120) on `web_fetch` / `boc web fetch`.
 * Unset keeps readable text; a requested
 * timeout above the configured client timeout
 * caps at it and says so; junk refuses by
 * name. The fixture page is served on
 * loopback and fetched with the user's own
 * --allow-private opt-in; nothing external is
 * contacted or stored.
 * Usage: node scripts/screenshot-webfetch-format.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-webfetch-shot-"));
mkdirSync(join(fixture, "config", "better-opencode"), { recursive: true });
const page = "<html><head><title>Guide</title></head><body><h1>Guide</h1>" +
  "<p>See <a href=\"https://example.com/docs\">the <strong>docs</strong></a>.</p>" +
  "<ul><li>one</li><li>two</li></ul><script>alert(1)</script></body></html>";
const server = createServer((req, res) => {
  res.writeHead(200, { "content-type": "text/html" });
  res.end(page);
});
await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const url = `http://127.0.0.1:${server.address().port}/guide`;

const env = { ...process.env, XDG_CONFIG_HOME: join(fixture, "config") };
delete env.OPENCODE_CONFIG;
delete env.OPENCODE_CONFIG_DIR;
delete env.BOC_SEARXNG_URL;
const run = async (args, expectFail = false) => {
  try {
    const { stdout, stderr } = await execFileAsync(boc, args, { env, cwd: fixture });
    if (expectFail) throw new Error(`boc ${args.join(" ")} unexpectedly succeeded`);
    return (stderr + stdout).trimEnd();
  } catch (err) {
    if (!expectFail) throw err;
    return String(err.stderr + err.stdout).trimEnd();
  }
};

const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");
try {
  show("boc web fetch <fixture>/guide --allow-private   # unset: standing readable text",
    await run(["web", "fetch", url, "--allow-private"]));
  show("boc web fetch <fixture>/guide --allow-private --format markdown --timeout 5",
    await run(["web", "fetch", url, "--allow-private", "--format", "markdown", "--timeout", "5"]));
  show("boc web fetch <fixture>/guide --allow-private --timeout 60   # caps at the configured 20s, says so",
    (await run(["web", "fetch", url, "--allow-private", "--timeout", "60"])).split("\n")[0]);
  show("boc web fetch <fixture>/guide --format bogus   # junk refuses by name, nothing fetched",
    await run(["web", "fetch", url, "--format", "bogus"], true));
  show("boc web fetch <fixture>/guide --timeout 121   # above OpenCode's documented 120s maximum",
    await run(["web", "fetch", url, "--timeout", "121"], true));
  show("boc permissions check webfetch https://example.com/docs   # the URL is the gate resource",
    await run(["permissions", "check", "webfetch", "https://example.com/docs"]));
} finally {
  server.close();
}

const shown = lines.join("\n").split(url).join("<fixture>/guide").split(fixture).join("<fixture>");
for (const needle of [
  "the docs (https://example.com/docs)",
  "format markdown, timeout 5s",
  "# Guide",
  "[the **docs**](https://example.com/docs)",
  "timeout 20s (capped at the configured limit)",
  "--format must be markdown, text or html",
  "--timeout exceeds the documented maximum of 120 seconds",
  "ask",
]) {
  if (!shown.includes(needle)) {
    console.error(`output is missing ${JSON.stringify(needle)} -- refusing to render`);
    console.error(shown);
    process.exit(1);
  }
}
if (shown.includes("alert(1)") || shown.includes(fixture)) {
  console.error("script chrome or fixture path echoed -- refusing to render");
  process.exit(1);
}

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Webfetch format and timeout</h1>
<p>Real CLI output against a throwaway local fixture page (round 350): web_fetch takes OpenCode's format (markdown/text/html) and timeout in seconds (documented maximum 120). Unset keeps the standing readable-text rendering and configured timeout byte-identically — OpenCode's markdown and 30s defaults are not adopted; a requested timeout can only shorten the configured client timeout and the cap is named in the header. Junk refuses by argument name with values never echoed, the SSRF guard and binary refusal apply to every format, and the requested URL stays the permission resource. Nothing external was contacted or stored.</p>
<pre>${esc(shown)}</pre></main>`;
const htmlPage = join(fixture, "webfetch-format.html");
writeFileSync(htmlPage, html);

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

const out = join(root, "docs", "screenshots", "webfetch-format.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"),
  "--window-size=1280,1100",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + htmlPage,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/webfetch-format.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
