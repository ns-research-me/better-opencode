#!/usr/bin/env node
/* Regenerate docs/screenshots/env-fallback.png
 * from REAL `boc` output against a throwaway
 * fixture config (the developer's real
 * config/sessions are never read or written).
 * Round 299: a native V2 provider `env` array is
 * an ordered fallback chain — with only the
 * fallback variable set, `boc models` shows the
 * chain (names only, set, first set wins) and a
 * dry-run turn names the fallback as the key
 * source. The dummy value never appears.
 * Shapes are asserted before rendering.
 * Usage: node scripts/screenshot-env-fallback.mjs */
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const boc = join(root, "target", "debug", process.platform === "win32" ? "boc.exe" : "boc");
if (!existsSync(boc)) {
  execFileSync("cargo", ["build", "-p", "boc-cli"], { cwd: root, stdio: "inherit" });
}

const fixture = mkdtempSync(join(tmpdir(), "boc-env-fallback-shot-"));
const repo = join(fixture, "parser");
const globalDir = join(fixture, "opencode-global");
mkdirSync(repo, { recursive: true });
mkdirSync(globalDir, { recursive: true });
mkdirSync(join(fixture, "config", "better-opencode"), { recursive: true });
writeFileSync(join(globalDir, "opencode.json"), JSON.stringify({
  providers: {
    acme: {
      name: "Acme",
      package: "@opencode/ai/providers/openai-compatible",
      env: ["ACME_API_KEY", "ACME_FALLBACK_KEY"],
      settings: { baseURL: "https://llm.acme.example/v1" },
      models: { "qwen3-coder": {} },
    },
  },
}) + "\n");

const env = {
  ...process.env,
  XDG_CONFIG_HOME: join(fixture, "config"),
  OPENCODE_CONFIG_DIR: globalDir,
  ACME_FALLBACK_KEY: "dummy-fixture-value",
};
delete env.OPENCODE_CONFIG;
delete env.ACME_API_KEY;
const run = (args) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env, cwd: repo });
  if (r.status !== 0) throw new Error(`boc ${args.join(" ")} failed: ${r.stderr}`);
  return (r.stderr + r.stdout).trimEnd();
};

const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");
show("boc models acme   # env chain, only the fallback variable is set",
  run(["models", "acme"]));
const dry = run(["chat", "--dry-run", "acme", "qwen3-coder", "hello"])
  .split("\n")
  .filter((line) =>
    line.startsWith("dry run") ||
    line.startsWith("provider:") ||
    line.includes("0 warning(s)"))
  .join("\n");
show("boc chat --dry-run acme qwen3-coder hello   # key source only (trimmed)", dry);

if (existsSync(join(fixture, "config", "better-opencode", "sessions.db"))) {
  console.error("a session store was created -- refusing to render");
  process.exit(1);
}
const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of [
  "acme  Acme  https://llm.acme.example/v1  (from global (opencode))",
  "key env: ACME_API_KEY \u2192 ACME_FALLBACK_KEY (set, first set wins)",
  "key: env ACME_FALLBACK_KEY",
  "0 warning(s)",
]) {
  if (!shown.includes(needle)) {
    console.error(`output is missing ${JSON.stringify(needle)} -- refusing to render`);
    console.error(shown);
    process.exit(1);
  }
}
if (shown.includes("dummy-fixture-value") ||
    shown.includes("not applied as fallbacks")) {
  console.error("secret value or stale warning leaked -- refusing to render");
  process.exit(1);
}

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Provider env fallback chain</h1>
<p>Real CLI output against a throwaway fixture (round 299): the global config declares env [ACME_API_KEY, ACME_FALLBACK_KEY] and only the fallback variable is set (dummy value, never shown). boc models lists the chain in order — set, first set wins — and a dry-run turn names env ACME_FALLBACK_KEY as the key source with 0 warnings. Nothing was contacted or stored.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "env-fallback.html");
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

const out = join(root, "docs", "screenshots", "env-fallback.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1100",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/env-fallback.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
