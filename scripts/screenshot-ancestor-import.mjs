#!/usr/bin/env node
/* Regenerate docs/screenshots/ancestor-import.png
 * from REAL `boc import --ancestors` output
 * against a throwaway fixture (the developer's
 * real config/sessions are never read or written).
 * Round 303: importing a monorepo package's
 * opencode.json with the explicit --ancestors
 * opt-in merges the git root's config under it
 * (farthest first, named file last, sources named
 * by distance); plain import reads only the named
 * file.
 * Usage: node scripts/screenshot-ancestor-import.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-ancestor-import-shot-"));
const repo = join(fixture, "repo");
const pkg = join(repo, "packages", "web");
mkdirSync(join(repo, ".git"), { recursive: true });
mkdirSync(join(repo, ".opencode"), { recursive: true });
mkdirSync(pkg, { recursive: true });
mkdirSync(join(fixture, "config"), { recursive: true });
mkdirSync(join(fixture, "config-plain"), { recursive: true });
writeFileSync(join(repo, ".opencode", "opencode.jsonc"),
  '{ "small_model": "acme/small", }\n');
writeFileSync(join(repo, "opencode.json"), JSON.stringify({
  model: "acme/ancestor",
  permission: { bash: "deny" },
  provider: { acme: { name: "Ancestor Acme",
    options: { baseURL: "https://ancestor.example/v1" },
    models: { big: {} } } },
}));
writeFileSync(join(pkg, "opencode.json"), JSON.stringify({
  model: "acme/named",
  permission: { edit: "ask" },
  provider: { acme: { name: "Named Acme" } },
}));

const envFor = (config) => {
  const env = { ...process.env, HOME: fixture, XDG_CONFIG_HOME: join(fixture, config) };
  delete env.OPENCODE_CONFIG;
  delete env.OPENCODE_CONFIG_DIR;
  return env;
};
const named = join(pkg, "opencode.json");
const plain = spawnSync(boc, ["import", "--json", named],
  { encoding: "utf8", env: envFor("config-plain") });
if (plain.status !== 0) throw new Error(`plain boc import failed: ${plain.stderr}`);
const r = spawnSync(boc, ["import", "--ancestors", "--json", named],
  { encoding: "utf8", env: envFor("config") });
if (r.status !== 0) throw new Error(`boc import --ancestors failed: ${r.stderr}`);
const plainJson = JSON.parse(plain.stdout);
const out = JSON.parse(r.stdout);

const problems = [];
const expect = (cond, label) => { if (!cond) problems.push(label); };
expect(plainJson.small_model === null && !("import_sources" in plainJson),
  "plain import reads only the named file");
expect(out.ancestors === true, "ancestors flag reported");
expect(JSON.stringify(out.import_sources) === JSON.stringify([
  "ancestor project (../../.opencode/opencode.jsonc)",
  "ancestor project (../../opencode.json)",
  "named file (applied last)",
]), "sources farthest-first, named last");
expect(out.default_model === "acme/named", "named model wins");
expect(out.small_model === "acme/small", "ancestor small_model applies");
expect(out.providers[0].name === "Named Acme", "named provider name wins");
expect(out.providers[0].base_url === "https://ancestor.example/v1",
  "ancestor provider base_url inherited (deep merge)");
expect(out.permission_configured === true, "permission merged");
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  process.exit(1);
}

const shown = [
  "$ boc import --ancestors --json repo/packages/web/opencode.json",
  JSON.stringify({
    ancestors: out.ancestors,
    import_sources: out.import_sources,
    default_model: out.default_model,
    small_model: out.small_model,
    providers: out.providers.map((p) => ({
      id: p.id, name: p.name, base_url: p.base_url, models: p.models })),
    permission_tools: out.permission_tools,
  }, null, 2),
  "# plain `boc import` of the same file: small_model null, no import_sources",
].join("\n");

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Ancestor import (boc import --ancestors)</h1>
<p>Real CLI output against a throwaway fixture. Round 303: --ancestors is the explicit opt-in merging the git-bounded chain farthest-first under the named file (named wins, objects deep-merge, sources named by distance); plain import still reads only the named file.</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "ancestor-import.html");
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

const png = join(root, "docs", "screenshots", "ancestor-import.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,900",
  "--virtual-time-budget=6000", "--screenshot=" + png, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(png).size;
if (size < 10000) throw new Error(png + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/ancestor-import.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
