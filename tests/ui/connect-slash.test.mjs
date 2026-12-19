/* Round 107 /connect: the command OpenCode users type to add
 * a provider went to the model as a prompt; the key fields
 * existed, buried in Settings. /connect [provider|mcp] now
 * opens Settings scrolled to that provider's password field
 * and focuses it (custom -> endpoint form, mcp -> catalog, no
 * argument -> API keys section). It connects nothing by
 * itself — saving a key (OS keyring) or the env var does.
 * The argument is a provider name only: an unrecognised one
 * refuses WITHOUT being repeated, because the likeliest such
 * argument is a pasted API key. Parser exercised for real by
 * extracting it; wiring is static contract (the Tauri shell
 * cannot compile on the dev VM — missing webkit2gtk/gtk);
 * the DEMO scene exercises the real handler in check-ui.mjs.
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const app = read("ui/app.js");
const html = read("ui/index.html");
const shots = read("scripts/screenshots.mjs");

const helperSrc = app.slice(app.indexOf("function parseConnectSlash"),
  app.indexOf("/* Open the field /connect named"));
const parse = new Function(helperSrc + "\nreturn parseConnectSlash;")();

test("no argument opens the API keys section", () => {
  assert.deepEqual(parse(""), { provider: null, label: "API keys" });
  assert.deepEqual(parse("   "), { provider: null, label: "API keys" });
});

test("provider ids and labels resolve, case/space/underscore-free", () => {
  assert.equal(parse("experiential-labs").provider, "experiential-labs");
  assert.equal(parse("Experiential Labs").provider, "experiential-labs");
  assert.equal(parse("experiential_labs").provider, "experiential-labs");
  assert.equal(parse("opencode-zen").provider, "opencode-zen");
  assert.equal(parse("OpenCode Zen").label, "OpenCode Zen");
  assert.equal(parse("inferway").provider, "inferway");
  assert.equal(parse("uncensoredlabs").provider, "uncensoredlabs");
  assert.equal(parse("openrouter").provider, "openrouter");
});

test("short aliases resolve to the same provider", () => {
  assert.equal(parse("zen").provider, "opencode-zen");
  assert.equal(parse("experiential").provider, "experiential-labs");
  assert.equal(parse("uncensored").provider, "uncensoredlabs");
  assert.equal(parse("open-router").provider, "openrouter");
  assert.equal(parse("custom").provider, "custom");
  assert.equal(parse("endpoint").provider, "custom");
  assert.equal(parse("mcp").provider, "mcp");
});

test("an unrecognised argument refuses and is never repeated", () => {
  const fakeKey = "sk-demo-not-a-real-key";
  const err = parse(fakeKey).error;
  assert.match(err, /does not know that provider/);
  assert.match(err, /never paste a key in the composer/);
  assert.match(err, /Nothing was opened, checked or sent/);
  assert.ok(!err.includes(fakeKey), "the argument must not be echoed");
  assert.ok(!parse("--bogus").error.includes("--bogus"));
  assert.ok(parse("two providers").error);
  assert.ok(parse("inferway extra").error);
});

test("built-in, autocomplete info and palette fill are wired", () => {
  assert.match(app, /"remember", "connect",/);
  assert.match(app, /connect: "Connect a provider/);
  assert.match(app, /add\("action", "Connect a provider\\u2026", "\/connect"/);
  assert.match(app, /input\.value = "\/connect ";/);
});

test("the handler opens and focuses the named field, honestly", () => {
  assert.match(app, /case "connect": \{/);
  assert.match(app, /openConnectProvider\(parsed\)/);
  assert.match(app, /\$\("key-" \+ parsed\.provider\)/);
  assert.match(app, /field\.scrollIntoView\(\{ block: "center" \}\)/);
  assert.match(app, /field\.focus\(\)/);
  assert.match(app, /connects nothing by itself/);
  assert.match(app, /parsed\.provider === "mcp"/);
  assert.match(app, /\$\("custom-base-url"\)/);
});

test("no key is accepted, stored or sent by /connect itself", () => {
  const body = app.slice(app.indexOf("function parseConnectSlash"),
    app.indexOf("function runBuiltinSlash"));
  assert.ok(!body.includes("set_api_key"));
  assert.ok(!body.includes("localStorage"));
  assert.ok(!body.includes("sendMessage"));
});

test("Settings documents it; DEMO scene is registered", () => {
  assert.match(html, /<kbd>\/connect \[status\|provider\]<\/kbd>/);
  assert.match(html, /never paste a key in the composer/);
  assert.match(html, /\/details \/find \/remember \/connect \/variant \/effort \/language \/lang \/pin/);
  assert.match(html, /id="api-keys-heading"/);
  assert.match(app, /scene === "connect-slash"/);
  assert.match(app, /"\/connect experiential labs"/);
  assert.match(shots, /"remember-slash",\s*"connect-slash",\s*"variant",\s*"language",\s*"settings-section",\s*"tasks-slash",\s*"model-slash",\s*"search-slash", "export-format", "export-sanitize-desktop", "new-title", "resume-slash",\s*"mcp-slash", "diff-slash", "terminal-slash", "help-slash", "undo-slash", "sidebar-slash", "project-slash", "worktree-slash", "queue-slash", "attach-slash", "history-slash", "notify-slash", "tray-slash", "update-slash", "setup-slash", "voice-slash", "status-slash", "mode-slash", "context-slash", "drafts-slash", "jump-slash", "archived-slash", "pinned-slash", "fork-prompt", "edit-slash", "copy-slash", "compact-keep", "thinking-slash", "details-slash", "theme-slash", "tasks-status", "find-slash", "sidebar-status", "diff-status", "terminal-status", "mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"]/);
});
