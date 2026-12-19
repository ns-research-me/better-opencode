/* Round 84 design audit: familiar-to-OpenCode layout without copying
 * its name/logo/trade dress. Static contract checks (the Tauri shell
 * cannot compile on the dev VM): model + Plan/Build live in the
 * composer footer where prompt-adjacent controls are expected, the
 * top bar no longer wraps around them, sessions outrank worktrees in
 * the sidebar, familiar chords are the documented ones, and built-in
 * slash commands are intercepted locally (custom Markdown commands
 * keep precedence; // still escapes to a literal prompt).
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const html = read("ui/index.html");
const app = read("ui/app.js");
const i18n = read("ui/i18n.js");
const css = read("ui/styles.css");

test("layout: model picker + Plan/Build sit in the composer footer, not the top bar", () => {
  const topbar = html.slice(html.indexOf('id="topbar"'), html.indexOf('id="demo-banner"'));
  assert.ok(!topbar.includes('id="model-select"'), "model picker must leave the top bar");
  assert.ok(!topbar.includes('id="mode-plan"'), "Plan/Build must leave the top bar");
  const composer = html.slice(html.indexOf('id="composer"'), html.indexOf('id="diff-pane"'));
  for (const id of ["model-select", "mode-plan", "mode-build", "model-free-badge", "composer-hint"]) {
    assert.ok(composer.includes(`id="${id}"`), `${id} belongs in the composer footer`);
  }
  /* Prompt first, controls under it (the familiar reading order). */
  assert.ok(composer.indexOf('id="composer-input"') < composer.indexOf('id="model-select"'));
  assert.match(css, /\.composer-footer/);
});

test("layout: sessions outrank worktrees in the sidebar", () => {
  assert.ok(html.indexOf('id="session-list"') < html.indexOf('id="worktree-box"'),
    "session list must come before the worktree panel");
  assert.ok(html.indexOf('id="session-search"') < html.indexOf('id="worktree-box"'));
});

test("shortcuts: familiar chords are the documented ones", () => {
  assert.match(html, /title="Command palette \(Ctrl\+P\)"/);
  assert.match(i18n, /Ctrl\+P palette/);
  assert.ok(!i18n.includes("Ctrl+Shift+P"), "Ctrl+Shift+P is only an alias now");
  assert.match(html, /<kbd>Ctrl\+B<\/kbd>/);
  assert.match(html, /<kbd>Ctrl\+O<\/kbd>/);
  assert.match(app, /k === "b"/);
  assert.match(app, /k === "o"/);
  /* The leader key is deliberately not adopted: Ctrl+X is Cut in a
   * desktop text field, and the audit doc must say so. */
  const audit = read("docs/DESIGN-AUDIT.md");
  assert.match(audit, /Ctrl\+X/);
  assert.match(audit, /[Cc]ut/);
});

test("built-in slash commands are local; custom commands keep precedence", () => {
  for (const name of ["new", "models", "sessions", "plan", "build", "undo", "redo",
    "diff", "terminal", "settings", "mcp", "export", "help", "compact"]) {
    assert.ok(app.includes(`"${name}"`), `built-in /${name} must exist`);
  }
  assert.match(app, /function runBuiltinSlash\(/);
  assert.match(app, /state\.customCommands\.some/);
  /* /compact is real since round 92 (preview + confirm, offline
   * summary); automatic in-turn compaction still exists too. */
  assert.match(app, /compactSessionHistory/);
  assert.match(app, /automatic in-turn/);
  /* Composer submit consults built-ins before sending a turn. */
  const submit = app.slice(app.indexOf('$("composer").addEventListener("submit"'));
  assert.ok(submit.indexOf("runBuiltinSlash") < submit.indexOf("sendMessage"));
});

test("/init drafts AGENTS.md via the backend; DEMO writes nothing", () => {
  assert.match(app, /"init", "thinking", "details", "find", "remember", "connect",\s*"variant", "effort", "language", "lang",\s*"pin", "unpin", "archive", "unarchive", "delete", "stop",\s*"permissions", "tasks", "todos", "search", "sidebar", "project", "folder",\s*"worktree", "worktrees", "queue", "attach", "history", "notify", "tray",\s*"update", "updates", "setup", "wizard", "onboarding", "voice", "status", "mode", "context", "drafts", "jump", "archived", "pinned", "shell", "zoom", "wrap", "follow", "density", "width", "motion", "contrast", "sendkey", "linenumbers", "tabsize", "spellcheck", "autocorrect", "autocomplete", "fontsize", "lineheight", "font", "paragraph", "codesize", "headings"\]/);
  assert.match(app, /case "init":/);
  assert.match(app, /invoke\("init_project_instructions"/);
  /* DEMO mock is labelled simulated and claims no write. */
  assert.match(app, /case "init_project_instructions":/);
  assert.match(app, /DEMO: \/init simulated — no file was written/);
  /* Documented in Settings' built-in list. */
  assert.match(html, /\/init \/thinking \/compact \/details \/find \/remember \/connect \/variant \/effort \/language \/lang \/pin \/unpin \/archive \/unarchive \/delete \/stop \/permissions \/tasks \/todos \/search \/sidebar \/project \/folder \/worktree \/worktrees \/queue \/attach \/history \/notify \/tray \/update \/updates \/setup \/wizard \/onboarding \/voice \/status \/mode \/context \/drafts \/jump \/archived \/pinned\) and Markdown custom\/plugin/);
  /* Shell side: registered command, create-new only (no force
   * from the UI), core generator does the work. */
  const shell = read("src-tauri/src/main.rs");
  assert.match(shell, /fn init_project_instructions\(/);
  assert.match(shell, /write_init\(&root, false, false\)/);
  assert.match(shell, /init_project_instructions,\n/);
  /* CLI side exists too, with the same core call. */
  const cli = read("crates/cli/src/main.rs");
  assert.match(cli, /boc init \[project-folder\] \[--dry-run\] \[--force\] \[--json\]/);
});

/* Round 197 design pass (Nibal: "Looks vibe coded so no"):
 * neutral tokens, hairlines over cards/pills, near-white/black
 * primary actions, settings section nav, one composer control
 * row. Static contract checks like the rest of this file. */
test("round 197: restrained tokens, no gradients or glass", () => {
  assert.match(css, /--bg: #0a0a0b;/);
  assert.match(css, /--sidebar-bg: #050506;/);
  assert.match(css, /--primary-bg: #2b66d9;/);
  assert.match(css, /--radius: 6px;/);
  assert.match(css, /--radius-lg: 8px;/);
  assert.ok(!/linear-gradient|radial-gradient/.test(css),
    "no decorative gradients");
  assert.ok(!/backdrop-filter/.test(css), "no glassmorphism");
  /* Badges are status text, not pills. */
  assert.match(css, /\.badge \{[^}]*font-weight: 500;/s);
  assert.ok(!/\.badge \{[^}]*border-radius: 999px/s.test(css));
  /* Tool calls are bordered rows in the reading column
   * (approved mockup composition). */
  assert.match(css,
    /\.tool-card \{ max-width: var\(--column-width\); border: 1px solid var\(--border\);/);
  /* Sidebar project/worktree are plain sections, not boxes. */
  assert.match(css, /\.project-box \{[^}]*padding: 0 2px; \}/s);
  assert.ok(!/\.project-box \{[^}]*border:/s.test(css));
});

test("round 197: settings nav rail scrolls only, composer one row", () => {
  for (const id of ["appearance-heading", "language-heading",
    "api-keys-heading", "permission-rules-heading",
    "desktop-heading", "shortcuts-heading"]) {
    assert.ok(html.includes(`data-settings-nav="${id}"`),
      `settings nav must reach ${id}`);
    assert.ok(html.includes(`id="${id}"`), `${id} heading exists`);
  }
  assert.match(app, /function markSettingsNav\(/);
  assert.match(app, /data-settings-nav/);
  assert.match(css, /\.settings-nav \{/);
  assert.match(i18n, /settingsNavLabel:/);
  /* Attach/voice/send share the model/mode footer row; the hint
   * is its own quiet line under it. */
  const composer = html.slice(html.indexOf('id="composer"'),
    html.indexOf('id="diff-pane"'));
  const footer = composer.slice(composer.indexOf("composer-footer"),
    composer.indexOf("composer-row"));
  for (const id of ["model-select", "mode-build", "attach-image",
    "voice-input", "send-btn"]) {
    assert.ok(footer.includes(`id="${id}"`),
      `${id} belongs in the one composer footer row`);
  }
  /* Inline SVG line icons, not glyph/emoji iconography. */
  assert.match(html, /class="brand-mark"[^>]*><svg/);
  assert.match(html, /id="toggle-sidebar"[\s\S]*?<svg/);
  /* Empty state names where the controls actually are. */
  assert.match(app, /model and Plan\/Build mode sit under the prompt/);
  assert.ok(!app.includes("Pick a model above"));
});
