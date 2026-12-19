/* Round 154 permission rules status by typing:
 * /permissions opened Settings at the rules and refused
 * every argument (round 110), so asking how many
 * always-allow rules are in force meant opening Settings
 * (which reloads the rules) and reading the list by eye,
 * and mid-turn it refused to queue — exactly when
 * checking what a long turn may do without asking
 * matters. Now /permissions [status|show|hide|close]
 * (bare still opens at the rules) reports only the rules
 * already loaded, changing nothing; status/hide act
 * immediately mid-turn, bare/show wait. Status opens,
 * closes, reloads and changes nothing and repeats no
 * rule pattern; hide changes no rule. Parser, status
 * text and runner exercised for real (stubbed DOM);
 * wiring is static contract; the DEMO scene exercises
 * the real handler in check-ui.mjs. UI-only: no core/
 * CLI/shell change (shell still uncompiled on this VM —
 * missing webkit2gtk/gtk). Run: node --test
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
 * settings-section parser the runner scrolls with). */
const helperSrc = app.slice(
  app.indexOf("function parsePermissionsSlash"),
  app.indexOf("// ---------------------------------------------------------------- state + dom"));

function harness() {
  const modal = { hidden: true };
  const toasts = [];
  const opened = [];
  const state = { permissionRules: null,
    caps: { permissionRules: null } };
  const make = new Function("$", "toast", "DEMO", "state",
    "openSettingsSection", "parseSettingsSlash", "closeModal",
    helperSrc +
    "\nreturn { parsePermissionsSlash, permissionsStatusText," +
    " runPermissionsSlash };");
  const api = make(
    () => modal,
    (msg) => toasts.push(msg), false, state,
    async (parsed) => {
      opened.push(parsed.section);
      modal.hidden = false;
      if (!state.permissionRules) {
        state.caps.permissionRules = true;
        state.permissionRules = {
          path: "/home/someone/.config/permissions.json",
          file_exists: true,
          custom_count: 2,
          rules: [
            { tool: "read", pattern: null, decision: "allow",
              default: true },
            { tool: "bash", pattern: null, decision: "ask",
              default: true },
            { tool: "bash", pattern: "cargo test --secret-flag",
              decision: "allow", default: false },
            { tool: "web_fetch", pattern: null,
              decision: "deny", default: false },
          ],
        };
      }
      toasts.push("Settings — Permission rules. Opening this " +
        "section changes nothing by itself");
    },
    (name) => ({ section: name }),
    () => { modal.hidden = true; });
  return { ...api, modal, toasts, opened, state };
}

test("bare still opens; status/show/hide/close are verbs", () => {
  const h = harness();
  assert.deepEqual(h.parsePermissionsSlash(""),
    { action: "open" });
  assert.deepEqual(h.parsePermissionsSlash(null),
    { action: "open" });
  for (const arg of ["status", "STATUS", "report"]) {
    assert.deepEqual(h.parsePermissionsSlash(arg),
      { action: "status" }, arg);
  }
  for (const arg of ["show", "open"]) {
    assert.deepEqual(h.parsePermissionsSlash(arg),
      { action: "show" }, arg);
  }
  for (const arg of ["hide", "close"]) {
    assert.deepEqual(h.parsePermissionsSlash(arg),
      { action: "hide" }, arg);
  }
});

test("a tool name is not a filter; refuses unrepeated", async () => {
  const h = harness();
  for (const arg of ["bash", "status please", "--locked",
                     "allow bash"]) {
    const err = h.parsePermissionsSlash(arg).error;
    assert.match(err, /takes no arguments beyond/);
    assert.match(err, /does not filter or change a rule/);
    assert.ok(!err.includes(arg),
      "argument must not be echoed: " + arg);
  }
  assert.equal(await h.runPermissionsSlash("bash"), false);
  assert.equal(h.modal.hidden, true);
  assert.deepEqual(h.opened, []);
});

test("status text counts loaded rules, honest scope", () => {
  const h = harness();
  const open = h.permissionsStatusText({ open: true,
    demo: false, fileExists: true,
    rules: [
      { decision: "allow", isDefault: true, hasPattern: false },
      { decision: "ask", isDefault: true, hasPattern: false },
      { decision: "allow", isDefault: false, hasPattern: true },
      { decision: "deny", isDefault: false, hasPattern: false },
    ] });
  assert.match(open,
    /^Permissions: Settings open — 4 rules already loaded: 2 allow, 1 ask, 1 deny — 2 custom \(1 custom allow\), 2 built-in defaults, 1 pattern-scoped \(patterns are not repeated here\)\./);
  assert.match(open,
    /nothing was opened, closed, reloaded or changed/);
  const hidden = h.permissionsStatusText({ open: false,
    demo: true, fileExists: false,
    rules: [{ decision: "ask", isDefault: true,
              hasPattern: false }] });
  assert.match(hidden, /^Permissions: Settings hidden — 1 rule/);
  assert.match(hidden, /0 custom, 1 built-in default\./);
  assert.match(hidden, /No rules file yet in the loaded state/);
  assert.match(hidden, /put away, not changed/);
  assert.match(hidden, /DEMO: mock rules, nothing persists/);
});

test("not loaded and unavailable are never dressed as empty", () => {
  const h = harness();
  const notLoaded = h.permissionsStatusText({ open: false,
    rules: null, demo: false });
  assert.match(notLoaded, /have not loaded yet/);
  assert.match(notLoaded, /not proof no custom rule exists/);
  assert.doesNotMatch(notLoaded, /0 custom/);
  const unavailable = h.permissionsStatusText({ open: true,
    rules: null, unavailable: true, demo: false });
  assert.match(unavailable, /no list_permission_rules/);
  assert.match(unavailable, /they still apply/);
  assert.match(unavailable, /boc permissions/);
});

test("runner: status loads nothing, hide changes no rule", async () => {
  const h = harness();
  assert.equal(await h.runPermissionsSlash("status"), true);
  assert.equal(h.modal.hidden, true);
  assert.equal(h.state.permissionRules, null);
  assert.deepEqual(h.opened, []);
  assert.match(h.toasts.at(-1), /have not loaded yet/);
  assert.equal(await h.runPermissionsSlash("hide"), true);
  assert.match(h.toasts.at(-1), /already hidden/);
  assert.match(h.toasts.at(-1), /No rule was changed/);
  assert.equal(await h.runPermissionsSlash("show"), true);
  assert.equal(h.modal.hidden, false);
  assert.deepEqual(h.opened, ["permissions"]);
  assert.match(h.toasts.at(-1), /Permission rules shown/);
  assert.equal(await h.runPermissionsSlash("show"), true);
  assert.match(h.toasts.at(-1), /already open/);
  assert.equal(await h.runPermissionsSlash("status"), true);
  assert.equal(h.modal.hidden, false);
  assert.match(h.toasts.at(-1),
    /^Permissions: Settings open — 4 rules already loaded/);
  /* Status never repeats a pattern or the file path. */
  assert.ok(!h.toasts.at(-1).includes("cargo test"),
    "pattern must not be repeated");
  assert.ok(!h.toasts.at(-1).includes("/home/someone"),
    "path must not be repeated");
  assert.equal(await h.runPermissionsSlash("close"), true);
  assert.equal(h.modal.hidden, true);
  assert.match(h.toasts.at(-1), /changes no/);
  assert.match(h.toasts.at(-1), /stays in force/);
  assert.equal(await h.runPermissionsSlash("status"), true);
  assert.match(h.toasts.at(-1), /^Permissions: Settings hidden/);
  /* Bare keeps the round-110 open toast exactly. */
  assert.equal(await h.runPermissionsSlash(""), true);
  assert.match(h.toasts.at(-1),
    /Opening this section changes nothing by itself$/);
});

test("mid-turn queue path: status/hide now, bare/show wait", () => {
  assert.match(app,
    /Round 154: \/permissions status and hide act/);
  assert.match(app, /const permissionsMatch =/);
  assert.match(app,
    /runPermissionsSlash\(permissionsMatch\[2\] \|\| ""\)/);
  /* Custom Markdown /permissions still wins, queues verbatim. */
  assert.match(app,
    /cmd\.name\.toLowerCase\(\) === "permissions"\)\) \{\s*const parsed = parsePermissionsSlash/);
  /* Bare/show keep their text; invalid keeps its text. */
  assert.match(app, /opens Settings at the rules \\u2014 wait/);
  assert.match(app,
    /parsed\.error \+ " Your text stays in the composer\."/);
});

test("palette, autocomplete, Settings and DEMO scene wiring", () => {
  assert.match(app, /permissions: "Permission rules/);
  assert.match(app,
    /status, show, hide or close \(audit \/ revoke always-allow; status\/hide work mid-turn\)/);
  assert.match(app,
    /add\("action", t\("permissionRules"\), "\/permissions show",\s*\(\) => runPermissionsSlash\("show"\)/);
  assert.match(app,
    /add\("action", "Permission rules status",\s*"\/permissions status", \(\) => runPermissionsSlash\("status"\)/);
  assert.match(app, /case "permissions": \{/);
  assert.match(app, /runPermissionsSlash\(rest\)/);
  assert.match(html,
    /<kbd>\/permissions \[status\|show\|hide\|close\]<\/kbd>/);
  assert.match(html, /change no rule<\/strong>/);
  assert.match(html,
    /immediately mid-turn<\/strong> like <kbd>\/mcp status<\/kbd>/);
  assert.match(html, /\/permissions status\/hide, \/settings status\/hide, \/usage status\/hide, \/connect status, \/model status\/switch and \/variant status\/level and \/language status\/switch, \/project status, \/worktree status and \/sessions status and \/attach status\/remove\/clear management/);
  assert.match(app, /scene === "permissions-status"/);
  assert.match(app, /queueSubmit\("\/permissions status"\)/);
  assert.match(app, /queueSubmit\("\/permissions show"\)/);
  assert.match(shots, /"mcp-status", "permissions-status", "settings-status", "usage-status", "connect-status", "model-status", "variant-status", "language-status", "project-status", "worktree-status", "sessions-status", "attach-status", "undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
});
