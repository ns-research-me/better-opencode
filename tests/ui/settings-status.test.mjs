/* Round 155 settings status by typing: /settings
 * [section] (round 110) could open Settings but not
 * report or put it away — asking whether it is open,
 * which sections exist, or whether a typed API key is
 * still sitting unsaved meant opening it (which reloads
 * every section and rebuilds the key fields, discarding
 * typed-but-unsaved keys) and reading by eye, and
 * mid-turn it refused to queue. Now /settings
 * [status|show|hide|close|<section>] (bare still opens
 * as left) reports only the modal/form state already
 * here, changing nothing; status/hide act immediately
 * mid-turn, bare/show/a section wait. Status opens,
 * closes, reloads and changes nothing and counts
 * typed-but-unsaved key fields by presence only; hide
 * changes no setting. Parser, status text and runner
 * exercised for real (stubbed DOM); wiring is static
 * contract; the DEMO scene exercises the real handler
 * in check-ui.mjs. UI-only: no core/CLI/shell change
 * (shell still uncompiled on this VM — missing
 * webkit2gtk/gtk). Run: node --test
 * "tests/ui/*.test.mjs" */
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

/* Parser + status + runner, up to the state block (the
 * harness stubs openSettingsSection/closeModal and the
 * key-field DOM the runner counts by presence). */
const helperSrc = app.slice(app.indexOf("const SETTINGS_SECTIONS"),
  app.indexOf("// ---------------------------------------------------------------- state + dom"));

function harness() {
  const modal = { hidden: true };
  const inputs = [{ value: "" }, { value: "" }];
  const custom = { value: "" };
  const toasts = [];
  const opened = [];
  const make = new Function("$", "toast", "DEMO",
    "openSettingsSection", "closeModal",
    helperSrc +
    "\nreturn { parseSettingsSlash, settingsStatusText," +
    " unsavedKeyFieldCount, runSettingsSlash };");
  const api = make(
    (id) => id === "settings-modal" ? modal
      : id === "api-key-fields"
        ? { querySelectorAll: () => inputs }
        : id === "custom-api-key" ? custom : null,
    (msg) => toasts.push(msg), false,
    async (parsed) => {
      opened.push(parsed.section);
      modal.hidden = false;
      /* Opening rebuilds the key fields (openSettings),
       * discarding typed-but-unsaved text. */
      for (const input of inputs) input.value = "";
      if (parsed.section) {
        toasts.push("Settings — " + parsed.label +
          ". Opening this section changes nothing by itself");
      }
    },
    () => { modal.hidden = true; });
  return { ...api, modal, inputs, custom, toasts, opened };
}

test("bare/section still open; status/show/hide/close are verbs", () => {
  const h = harness();
  assert.equal(h.parseSettingsSlash("").action, "open");
  assert.equal(h.parseSettingsSlash(null).section, null);
  assert.equal(h.parseSettingsSlash("keys").action, "open");
  assert.equal(h.parseSettingsSlash("keys").section, "keys");
  assert.equal(h.parseSettingsSlash("api keys").section, "keys");
  for (const arg of ["status", "STATUS", "report"]) {
    assert.equal(h.parseSettingsSlash(arg).action, "status", arg);
  }
  for (const arg of ["show", "open"]) {
    assert.equal(h.parseSettingsSlash(arg).action, "show", arg);
  }
  for (const arg of ["hide", "close"]) {
    assert.equal(h.parseSettingsSlash(arg).action, "hide", arg);
  }
});

test("unknown section refuses unrepeated, opens nothing", async () => {
  const h = harness();
  for (const arg of ["nope-section", "status please",
                     "<redacted>"]) {
    const err = h.parseSettingsSlash(arg).error;
    assert.match(err, /does not know that section/);
    assert.match(err, /never paste a key in the composer/);
    assert.ok(!err.includes(arg),
      "argument must not be echoed: " + arg);
  }
  assert.equal(await h.runSettingsSlash("nope-section"), false);
  assert.equal(h.modal.hidden, true);
  assert.deepEqual(h.opened, []);
});

test("status text: sections, unsaved presence, honest scope", () => {
  const h = harness();
  const sections = ["appearance", "language", "wizard", "keys",
    "custom", "context", "commands", "permissions", "desktop",
    "updates", "shortcuts"];
  const open = h.settingsStatusText({ open: true, sections,
    unsavedKeys: 2, demo: false });
  assert.match(open, /^Settings: open — 11 sections \(appearance/);
  assert.match(open, /2 API-key fields hold typed-but-unsaved/);
  assert.match(open, /presence only, never repeated/);
  assert.match(open, /reopening rebuilds the fields and discards/);
  assert.match(open,
    /nothing was opened, closed, reloaded or changed/);
  const hidden = h.settingsStatusText({ open: false, sections,
    unsavedKeys: 0, demo: true });
  assert.match(hidden, /^Settings: hidden — 11 sections/);
  assert.match(hidden,
    /No API-key field holds typed-but-unsaved text/);
  assert.match(hidden, /put away, not changed/);
  assert.match(hidden, /DEMO: mock settings, nothing persists/);
});

test("unsaved count is presence only, custom key included", () => {
  const h = harness();
  assert.equal(h.unsavedKeyFieldCount(), 0);
  h.inputs[0].value = "  ";
  assert.equal(h.unsavedKeyFieldCount(), 0);
  h.inputs[0].value = "typed-secret-value";
  h.custom.value = "custom-secret-value";
  assert.equal(h.unsavedKeyFieldCount(), 2);
});

test("runner: status changes nothing, hide warns, show discards", async () => {
  const h = harness();
  assert.equal(await h.runSettingsSlash("status"), true);
  assert.equal(h.modal.hidden, true);
  assert.deepEqual(h.opened, []);
  assert.match(h.toasts.at(-1), /^Settings: hidden — 11 sections/);
  assert.equal(await h.runSettingsSlash("hide"), true);
  assert.match(h.toasts.at(-1), /already hidden/);
  assert.match(h.toasts.at(-1), /No setting was changed/);
  assert.equal(await h.runSettingsSlash("show"), true);
  assert.equal(h.modal.hidden, false);
  assert.match(h.toasts.at(-1), /^Settings shown/);
  assert.equal(await h.runSettingsSlash("show"), true);
  assert.match(h.toasts.at(-1), /already open/);
  h.inputs[1].value = "typed-secret-value";
  assert.equal(await h.runSettingsSlash("status"), true);
  assert.match(h.toasts.at(-1),
    /1 API-key field holds typed-but-unsaved/);
  assert.ok(!h.toasts.at(-1).includes("typed-secret-value"),
    "key value must not be repeated");
  assert.equal(await h.runSettingsSlash("close"), true);
  assert.equal(h.modal.hidden, true);
  assert.match(h.toasts.at(-1), /changes no setting/);
  assert.match(h.toasts.at(-1), /still holds typed-but-unsaved/);
  assert.ok(!h.toasts.at(-1).includes("typed-secret-value"),
    "key value must not be repeated");
  /* Reopening rebuilds the fields: the typed key is gone,
   * exactly as the hide toast said. */
  assert.equal(await h.runSettingsSlash("show"), true);
  assert.equal(h.unsavedKeyFieldCount(), 0);
  /* A section keeps the round-110 open-and-scroll toast;
   * bare keeps the plain open with no toast of its own. */
  assert.equal(await h.runSettingsSlash("permissions"), true);
  assert.match(h.toasts.at(-1),
    /Opening this section changes nothing by itself$/);
  const before = h.toasts.length;
  assert.equal(await h.runSettingsSlash(""), true);
  assert.equal(h.toasts.length, before);
});

test("mid-turn queue path: status/hide now, open forms wait", () => {
  assert.match(app,
    /Round 155: \/settings status and hide act immediately/);
  assert.match(app, /const settingsMatch =/);
  assert.match(app,
    /runSettingsSlash\(settingsMatch\[2\] \|\| ""\)/);
  /* Custom Markdown /settings still wins, queues verbatim. */
  assert.match(app,
    /cmd\.name\.toLowerCase\(\) === "settings"\)\) \{\s*const parsed = parseSettingsSlash/);
  /* Bare/show/a section keep their text; invalid too. */
  assert.match(app, /opens Settings \\u2014 wait for this turn/);
  assert.match(app,
    /parsed\.error \+ " Your text stays in the composer\."/);
});

test("palette, autocomplete, Settings and DEMO scene wiring", () => {
  assert.match(app, /settings: "Settings/);
  assert.match(app,
    /status, show, hide, close, or a section \(keys, permissions/);
  assert.match(app,
    /add\("action", "Open settings", "Ctrl\+, \\u00b7 \/settings show",\s*\(\) => runSettingsSlash\("show"\)/);
  assert.match(app,
    /add\("action", "Settings status", "\/settings status",\s*\(\) => runSettingsSlash\("status"\)/);
  assert.match(app, /case "settings": \{/);
  assert.match(app, /runSettingsSlash\(rest\)/);
  assert.match(html,
    /<kbd>\/settings \[status\|show\|hide\|close\|section\]<\/kbd>/);
  assert.match(html, /by presence only, never repeated<\/strong>/);
  assert.match(html, /change no setting<\/strong>/);
  assert.match(html,
    /immediately mid-turn<\/strong> like <kbd>\/permissions status<\/kbd>/);
  assert.match(html, /\/settings status\/hide, \/usage status\/hide, \/connect status, \/model status\/switch and \/variant status\/level and \/language status\/switch, \/project status, \/worktree status and \/sessions status and \/attach status\/remove\/clear management/);
  assert.match(app, /scene === "settings-status"/);
  assert.match(app, /queueSubmit\("\/settings status"\)/);
  assert.match(app, /queueSubmit\("\/settings keys"\)/);
  assert.match(shots,
    /"mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
});
