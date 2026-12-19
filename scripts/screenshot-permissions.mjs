#!/usr/bin/env node
/* Regenerate docs/screenshots/permissions-cli.png from REAL
 * `boc permissions` output against a throwaway fixture config
 * (XDG_CONFIG_HOME points at the fixture; the developer's real
 * rules are never read or written). The flow shown is the flow
 * that ran: allow-always for one bash pattern, check explains it,
 * remove revokes it, check asks again. Key lines are asserted
 * before rendering.
 * Usage: node scripts/screenshot-permissions.mjs */
import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
if (!existsSync(boc)) {
  execFileSync("cargo", ["build", "-p", "boc-cli"], { cwd: root, stdio: "inherit" });
}

const fixture = mkdtempSync(join(tmpdir(), "boc-perms-shot-"));
const env = { ...process.env, XDG_CONFIG_HOME: join(fixture, "config") };
const run = (args) => execFileSync(boc, args, { encoding: "utf8", env });

const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");
show('boc permissions allow bash --pattern "cargo test"',
  run(["permissions", "allow", "bash", "--pattern", "cargo test"]));
show("boc permissions check bash cargo test --lib",
  run(["permissions", "check", "bash", "cargo", "test", "--lib"]));
show("boc permissions check bash rm -rf build",
  run(["permissions", "check", "bash", "rm", "-rf", "build"]));
show('boc permissions remove bash --pattern "cargo test"',
  run(["permissions", "remove", "bash", "--pattern", "cargo test"]));
show("boc permissions check bash cargo test --lib",
  run(["permissions", "check", "bash", "cargo", "test", "--lib"]));
const shown = lines.join("\n").split(fixture).join("<fixture>");

for (const needle of ['allow bash pattern="cargo test"',
                      'allow — rule: allow bash pattern="cargo test" [custom]',
                      "ask — rule: ask bash [default]",
                      "removed rule for bash"]) {
  if (!shown.includes(needle)) {
    console.error(`permissions output is missing ${JSON.stringify(needle)} -- refusing to render`);
    console.error(shown);
    process.exit(1);
  }
}
/* The revoke must actually flip the decision: last check asks. */
if (!shown.trimEnd().endsWith("ask — rule: ask bash [default]")) {
  console.error("final check does not ask after revoke -- refusing to render");
  console.error(shown);
  process.exit(1);
}

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0d1117;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Permission rules: audit &amp; revoke (boc permissions)</h1>
<p>Real CLI output against a throwaway fixture config. A pattern-scoped allow-always rule, check explaining which rule decides, then removal — after which the same call asks again.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "permissions.html");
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

const out = join(root, "docs", "screenshots", "permissions-cli.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,620",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/permissions-cli.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
