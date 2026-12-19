#!/usr/bin/env node
/* Regenerate every documentation screenshot (1280x820) from the DEMO
 * UI scenes, plus the docs-site landing page. DEMO data only -- these
 * show the interface, not a live backend, and are labelled as such.
 * Usage: node scripts/screenshots.mjs [scene ...]   (default: all)
 * CHROME_BIN overrides the Chromium binary. Run
 * scripts/build-docs-site.py first for the docs-site shot. */
import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, statSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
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

const SCENES = ["chat", "question", "permission", "mcp", "settings", "custom-provider",
  "diff", "compaction", "plan", "tasks", "attachments", "tools", "palette",
  "light", "commands", "updates", "context", "search", "usage", "memory",
  "worktrees", "hunks", "terminals", "onboarding", "arabic",
  "arabic-onboarding", "desktop", "voice", "fork", "permissions",
  "pin-archive", "thinking", "history", "slash", "stop", "queue",
  "slash-actions", "details", "find", "drafts", "latest", "copy-message",
  "prompt-nav",
  "session-nav",
  "pin-archive-slash",
  "delete-slash",
  "stop-slash",
  "slash-strict",
  "slash-typo",
  "remember-slash",
  "connect-slash",
  "variant",
  "language",
  "settings-section",
  "tasks-slash",
  "model-slash",
  "search-slash", "export-format", "export-sanitize-desktop", "new-title", "resume-slash",
  "mcp-slash", "diff-slash", "terminal-slash", "help-slash", "undo-slash", "sidebar-slash", "project-slash", "worktree-slash", "queue-slash", "attach-slash", "history-slash", "notify-slash", "tray-slash", "update-slash", "setup-slash", "voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"];

function shoot(url, out) {
  const profile = mkdtempSync(join(tmpdir(), "boc-shot-"));
  execFileSync(chrome, [
    "--headless=new", "--disable-gpu", "--no-sandbox", "--hide-scrollbars",
    "--user-data-dir=" + profile, "--window-size=1280,820",
    "--virtual-time-budget=6000", "--screenshot=" + out, url,
  ], { encoding: "utf8", timeout: 60000, stdio: ["ignore", "pipe", "pipe"] });
  const size = statSync(out).size;
  if (size < 10000) throw new Error(out + " suspiciously small (" + size + " bytes)");
  console.log("ok   " + out.replace(root + "/", "") + " (" + Math.round(size / 1024) + " KiB)");
}

const wanted = process.argv.slice(2);
const scenes = wanted.length ? wanted.filter((s) => s !== "docs-site") : SCENES;
for (const scene of scenes) {
  if (!SCENES.includes(scene)) { console.error("unknown scene: " + scene); process.exit(2); }
  shoot("file://" + join(root, "ui", "index.html") + "?scene=" + scene,
    join(root, "docs", "screenshots", scene + ".png"));
}
if (!wanted.length || wanted.includes("docs-site")) {
  const siteIndex = join(root, "site", "index.html");
  if (!existsSync(siteIndex)) {
    console.error("site/index.html missing -- run scripts/build-docs-site.py first");
    process.exit(1);
  }
  shoot("file://" + siteIndex, join(root, "docs", "screenshots", "docs-site.png"));
}
console.log("screenshots done");
