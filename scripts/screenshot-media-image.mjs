#!/usr/bin/env node
/* Regenerate docs/screenshots/media-image.png
 * from REAL `boc` output against a throwaway
 * fixture config (the developer's real
 * config/sessions are never read or written).
 * Round 292: native V2 `media.image` is the
 * same limits as `attachment.image` — global
 * sets both spellings (valid media max_width
 * 1024 wins over attachment 1600), user media
 * sets max_height, project media lowers
 * max_width + sets auto_resize false (applies)
 * but cannot raise max_height (warned by its
 * own spelling, ignored) — and a 3000x100 PNG
 * refuses by name before storage or provider
 * contact (no resize codec here). Shapes are
 * asserted before rendering.
 * Usage: node scripts/screenshot-media-image.mjs */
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

const fixture = mkdtempSync(join(tmpdir(), "boc-media-shot-"));
const repo = join(fixture, "parser");
const globalDir = join(fixture, "opencode-global");
const userDir = join(fixture, "config", "better-opencode");
mkdirSync(repo, { recursive: true });
mkdirSync(globalDir, { recursive: true });
mkdirSync(userDir, { recursive: true });
writeFileSync(join(globalDir, "opencode.json"),
  JSON.stringify({ attachment: { image: { max_width: 1600,
      max_base64_bytes: 1048576 } },
    media: { image: { max_width: 1024 } },
    model: "inferway/qwen-x" }) + "\n");
writeFileSync(join(userDir, "config.json"),
  JSON.stringify({ media: { image: { max_height: 1200 } } }) + "\n");
writeFileSync(join(repo, "opencode.json"),
  JSON.stringify({ media: { image: { max_width: 800,
    max_height: 9999, auto_resize: false } } }) + "\n");
/* A real PNG header at 3000x100 (IHDR only; the
 * refusal reads dimensions from the header). */
const png = Buffer.alloc(33);
Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]).copy(png, 0);
png.writeUInt32BE(13, 8);
png.write("IHDR", 12, "ascii");
png.writeUInt32BE(3000, 16);
png.writeUInt32BE(100, 20);
png[24] = 8; png[25] = 2;
writeFileSync(join(fixture, "big.png"), png);

const env = {
  ...process.env,
  XDG_CONFIG_HOME: join(fixture, "config"),
  OPENCODE_CONFIG_DIR: globalDir,
};
delete env.OPENCODE_CONFIG;
const run = (args, expectFail = false) => {
  const r = spawnSync(boc, args, { encoding: "utf8", env, cwd: repo });
  if (!expectFail && r.status !== 0) throw new Error(`boc ${args.join(" ")} failed: ${r.stderr}`);
  if (expectFail && r.status === 0) throw new Error(`boc ${args.join(" ")} should have refused`);
  return (r.stderr + r.stdout).trimEnd();
};

const lines = [];
const show = (label, out) => lines.push(`$ ${label}`, out.trimEnd(), "");
show("boc config get media   # user config value (redacted display)",
  run(["config", "get", "media"]));
const dry = run(["chat", "--dry-run", "--default", "look at this"]);
const dryKept = dry.split("\n").filter((line) =>
  line.startsWith("[merged config warning]") ||
  line.startsWith("merged config:")).join("\n");
show("boc chat --dry-run --default \"look at this\"   # preview (trimmed)",
  dryKept);
show("boc chat --default --image ../big.png \"look\"   # 3000x100 PNG: refuses, stores nothing",
  run(["chat", "--default", "--image", "../big.png", "look"], true));

const problems = [];
if (existsSync(join(userDir, "sessions.db"))) {
  problems.push("a session store was created by the refused turn");
}
if (problems.length) {
  console.error("assertions failed -- refusing to render:\n" + problems.join("\n"));
  process.exit(1);
}

const shown = lines.join("\n").split(fixture).join("<fixture>");
for (const needle of ['"max_height": 1200',
                      "media.image.max_height in project config is ignored",
                      "attachment.image/media.image auto_resize false (from project (opencode.json), media.image), max_width 800 (from project (opencode.json), media.image), max_height 1200 (from user, media.image), max_base64_bytes 1048576 (from global (opencode))",
                      "image is 3000x100; attachment.image limits are 800x1200",
                      "auto_resize is off, so oversized images are rejected"]) {
  if (!shown.includes(needle)) {
    console.error(`output is missing ${JSON.stringify(needle)} -- refusing to render`);
    console.error(shown);
    process.exit(1);
  }
}

const esc = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const html = `<!doctype html><meta charset="utf-8"><style>
body{margin:0;background:#0a0a0b;color:#e6edf3;font:15px/1.55 ui-monospace,Menlo,Consolas,monospace}
main{padding:28px 34px}h1{font:600 17px system-ui,sans-serif;margin:0 0 4px}
p{color:#9aa7b4;font:13px system-ui,sans-serif;margin:0 0 16px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;margin:0}
</style><main><h1>Image limits (media.image, native V2)</h1>
<p>Real CLI output against a throwaway fixture (round 292): global config sets both spellings and valid media max_width wins, user media sets max_height 1200, and project media lowers max_width to 800 and sets auto_resize false (both apply) but cannot raise max_height (warned by its own spelling, ignored). A 3000x100 PNG refuses by name before anything is stored or contacted; oversized images are refused, not resized (no resize codec here).</p>
<pre>${esc(shown)}</pre></main>`;
const page = join(fixture, "media-image.html");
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

const out = join(root, "docs", "screenshots", "media-image.png");
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
  "--user-data-dir=" + join(fixture, "profile"), "--window-size=1280,1200",
  "--virtual-time-budget=6000", "--screenshot=" + out, "file://" + page,
], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
const size = statSync(out).size;
if (size < 10000) throw new Error(out + " suspiciously small (is the page blank?)");
console.log("ok   docs/screenshots/media-image.png (" + Math.round(size / 1024) + " KiB)");
console.log(shown);
