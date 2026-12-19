#!/usr/bin/env node
/* Regenerate docs/screenshots/variant-body-headers.png
 * from REAL `boc` output against a throwaway
 * fixture config (the developer's real
 * config/sessions are never read or written).
 * Round 313: per-variant `body`/`headers` merge
 * from trusted config after provider/model
 * values — qwen3-coder#deep's metadata/X-Team
 * are listed by name, its reserved
 * model/Authorization fields warn un-echoed,
 * values never listed.
 * Shapes are asserted before rendering.
 * Usage: node scripts/screenshot-provider-body.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-variant-body-headers-shot-"));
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
      settings: { baseURL: "https://llm.acme.example/v1" },
      body: {
        provider: { order: ["sekrit-route"] },
      },
      headers: { "X-Team": "sekrit-provider-team" },
      models: {
        "qwen3-coder": {
          headers: { "X-Team": "sekrit-model-team",
                     Authorization: "sekrit-auth" },
          body: {
            metadata: { team: "sekrit-team" },
            model: "sekrit-model",
          },
          variants: [
            {
              id: "deep",
              settings: { reasoningEffort: "high" },
              headers: { "X-Team": "sekrit-variant-team",
                     Authorization: "sekrit-variant-auth" },
              body: {
                metadata: { tier: "sekrit-tier" },
                model: "sekrit-variant-model",
              },
            },
          ],
        },
      },
    },
  },
}) + "\n");

const env = {
  ...process.env,
  XDG_CONFIG_HOME: join(fixture, "config"),
  OPENCODE_CONFIG_DIR: globalDir,
};
delete env.OPENCODE_CONFIG;
const run = (args) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env, cwd: repo });
  if (r.status !== 0) throw new Error(`boc ${args.join(" ")} failed: ${r.stderr}`);
  return (r.stderr + r.stdout).trimEnd();
};

const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");
show("boc models acme   # per-variant fields listed by name, reserved warned",
  run(["models", "acme"]));
const json = run(["models", "acme", "--json"])
  .split("\n")
  .filter((line) =>
    line.includes('"variant_request"') ||
    line.includes("qwen3-coder#deep body metadata") ||
    line.includes("is reserved"))
  .join("\n");
show("boc models acme --json   # variant_request + reserved fields warned, un-echoed (trimmed)", json);

if (existsSync(join(fixture, "config", "better-opencode", "sessions.db"))) {
  console.error("a session store was created -- refusing to render");
  process.exit(1);
}
const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of [
  "acme  Acme  https://llm.acme.example/v1  (from global (opencode))",
  "body: provider (values not shown)",
  "model body/headers: qwen3-coder body metadata; headers X-Team (values not shown)",
  "variant body/headers: qwen3-coder#deep body metadata; headers X-Team (values not shown)",
  '"variant_request"',
  'variant "deep" body.model is reserved',
  "Authorization is reserved",
]) {
  if (!shown.includes(needle)) {
    console.error(`output is missing ${JSON.stringify(needle)} -- refusing to render`);
    console.error(shown);
    process.exit(1);
  }
}
if (shown.includes("sekrit") ||
    shown.includes("body is not applied") ||
    shown.includes("headers are not applied")) {
  console.error("body value echoed or stale warning -- refusing to render");
  process.exit(1);
}

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Per-variant body and headers</h1>
<p>Real CLI output against a throwaway fixture (round 313): the global config sets per-variant body metadata and header X-Team for acme/qwen3-coder#deep — applied after provider and model values on chat/stream requests when deep is selected — plus reserved model and Authorization fields, warned by name and never sent. Values are never listed. Nothing was contacted or stored.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "variant-body-headers.html");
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

const out = join(root, "docs", "screenshots", "variant-body-headers.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1100",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/variant-body-headers.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
