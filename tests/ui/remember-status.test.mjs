/* Round 167 memory status mid-turn: /remember <note>
 * existed since round 106, but asking what memory is
 * loaded meant opening Settings, and mid-turn every
 * form refused to queue, exactly when checking beside
 * a long turn matters. Now status (also report)
 * reports the memory files in the listing already
 * loaded here — scopes and characters, never note
 * text, previews or paths — writes nothing, reads
 * nothing from disk, and acts immediately mid-turn,
 * while saving a note waits with its text kept,
 * because a note saved now could not join the
 * running turn's already-built context, and queued
 * prompts are not saved to memory. Only the exact
 * single words are verbs: "status please" is a note,
 * "-- status" saves the one-word note. Parser, status
 * text and runner exercised for real; wiring is
 * static contract; the DEMO scene exercises the real
 * handler in check-ui.mjs. UI-only: no core/CLI/shell
 * change (shell still uncompiled on this VM — missing
 * webkit2gtk/gtk).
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
const checks = read("scripts/check-ui.mjs");

const helperSrc = app.slice(app.indexOf("function parseRememberSlash"),
  app.indexOf("/* The one direct memory append"));

function harness(opts = {}) {
  const ctx = opts.noCtx ? null : {
    memory: [
      { scope: "project", original_chars: 210,
        truncated: false, path: "/secret/project/MEMORY.md",
        preview: "Parser rejects trailing commas" },
      { scope: "user", original_chars: 120,
        truncated: !!opts.truncated,
        path: "/secret/user/MEMORY.md",
        preview: "Prefers short answers" },
    ],
    project_root: "~/projects/parser",
  };
  const state = {
    sending: !!opts.turnRunning,
    turnInFlight: !!opts.turnRunning,
    promptQueue: opts.queue || [],
    projectContext: ctx,
    caps: { projectContext: opts.ctxCap,
      addMemory: opts.addCap },
  };
  const toasts = [];
  const saved = [];
  const make = new Function("state", "toast", "DEMO",
    "addMemoryNote",
    helperSrc +
    "\nreturn { parseRememberSlash, rememberStatusText," +
    " runRememberSlash };");
  const api = make(state, (msg) => toasts.push(msg),
    !!opts.demo,
    (scope, note) => saved.push([scope, note]));
  return { ...api, state, toasts, saved };
}

test("status/report join the note form; notes unchanged", () => {
  const h = harness();
  assert.deepEqual(h.parseRememberSlash("status"),
    { status: true });
  assert.deepEqual(h.parseRememberSlash("REPORT"),
    { status: true });
  assert.deepEqual(h.parseRememberSlash(" report "),
    { status: true });
  /* Only the exact single words are verbs. */
  assert.deepEqual(h.parseRememberSlash("status please"),
    { scope: "project", note: "status please" });
  assert.deepEqual(h.parseRememberSlash("-- status"),
    { scope: "project", note: "status" });
  assert.deepEqual(h.parseRememberSlash("--user status"),
    { scope: "user", note: "status" });
  assert.deepEqual(
    h.parseRememberSlash("Tests must run with --locked"),
    { scope: "project",
      note: "Tests must run with --locked" });
  assert.match(h.parseRememberSlash("").error,
    /Usage: \/remember \[status\|/);
  assert.match(h.parseRememberSlash("").error,
    /writes nothing/);
});

test("status text idle: scopes/chars, no note text", () => {
  const h = harness();
  const text = h.rememberStatusText(
    h.state.projectContext, { addCap: true });
  assert.match(text, /^Memory status: 2 memory files/);
  assert.match(text, /1 project, 1 user/);
  assert.match(text, /330 characters/);
  assert.match(text, /Saving works here/);
  assert.match(text, /not repeated here/);
  assert.ok(!text.includes("trailing commas"));
  assert.ok(!text.includes("Prefers short"));
  assert.ok(!text.includes("/secret/"));
  assert.ok(!text.includes("A turn is running"));
});

test("status text: unloaded/unavailable/unprobed honest", () => {
  const h = harness();
  const unloaded = h.rememberStatusText(null, {});
  assert.match(unloaded, /not loaded yet/);
  assert.match(unloaded, /claims no memory file count/);
  assert.match(unloaded, /not probed yet/);
  assert.match(unloaded, /does not claim it/);
  const unavailable = h.rememberStatusText(null,
    { unavailable: true, addCap: false });
  assert.match(unavailable, /no list_project_context/);
  assert.match(unavailable,
    /not the same as none existing/);
  assert.match(unavailable, /no add_memory command/);
  const trunc = harness({ truncated: true });
  assert.match(trunc.rememberStatusText(
    trunc.state.projectContext, {}),
    /1 truncated in context/);
  const demo = h.rememberStatusText(
    h.state.projectContext, { demo: true });
  assert.match(demo, /DEMO: mock listing/);
});

test("status text mid-turn: saving waits, queued unsaved", () => {
  const h = harness();
  const text = h.rememberStatusText(
    h.state.projectContext,
    { turnRunning: true, queued: 2 });
  assert.match(text, /A turn is running/);
  assert.match(text, /saving a note waits until it finishes/);
  assert.match(text, /already-built context/);
  assert.match(text,
    /2 queued prompts are unaffected and not saved to memory — they have not been sent yet\./);
  const one = h.rememberStatusText(
    h.state.projectContext,
    { turnRunning: true, queued: 1 });
  assert.match(one,
    /1 queued prompt is unaffected and not saved to memory — it has not been sent yet\./);
});

test("runner mid-turn: status/report write nothing", () => {
  const h = harness({ demo: true, turnRunning: true,
    queue: [{}] });
  h.runRememberSlash("status");
  assert.match(h.toasts.at(-1), /^Memory status:/);
  assert.match(h.toasts.at(-1), /A turn is running/);
  assert.match(h.toasts.at(-1),
    /1 queued prompt is unaffected/);
  h.runRememberSlash("report");
  assert.match(h.toasts.at(-1), /^Memory status:/);
  assert.deepEqual(h.saved, []);
  assert.equal(h.state.promptQueue.length, 1);
});

test("runner mid-turn: a note still waits", () => {
  const h = harness({ turnRunning: true });
  h.runRememberSlash("Parser is strict");
  assert.match(h.toasts.at(-1),
    /Wait for the current turn to finish/);
  assert.match(h.toasts.at(-1),
    /\/remember status reports/);
  assert.deepEqual(h.saved, []);
});

test("runner idle: notes save; unloaded reported", () => {
  const h = harness();
  h.runRememberSlash("Parser is strict");
  h.runRememberSlash("--user Short answers");
  assert.deepEqual(h.saved,
    [["project", "Parser is strict"],
     ["user", "Short answers"]]);
  const none = harness({ noCtx: true,
    turnRunning: true });
  none.runRememberSlash("status");
  assert.match(none.toasts.at(-1), /not loaded yet/);
  assert.match(none.toasts.at(-1), /A turn is running/);
  assert.deepEqual(none.saved, []);
});

test("mid-turn wiring, palette, autocomplete, shortcuts", () => {
  assert.match(app,
    /Round 167: \/remember status acts immediately/);
  assert.match(app, /const rememberMatch =/);
  assert.match(app,
    /case "remember": \{[\s\S]*?runRememberSlash\(rest\)/);
  assert.match(app,
    /remember: "Memory \\u2014 status reports loaded memory files \(works mid-turn\); a note saves it/);
  assert.match(app, /"Memory status", "\/remember status"/);
  assert.match(html,
    /<kbd>\/remember \[status\|note\]<\/kbd>/);
  assert.match(html,
    /Status acts <strong>immediately mid-turn<\/strong>/);
  assert.match(html,
    /\/export status and \/remember status/);
});

test("DEMO scene runs the real handler; shot registered", () => {
  assert.match(app, /scene === "remember-status"/);
  assert.match(app, /queueSubmit\("\/remember status"\)/);
  assert.match(app, /queueSubmit\("\/remember report"\)/);
  assert.match(app,
    /queueSubmit\("\/remember Parser is strict"\)/);
  assert.match(checks, /scene=remember-status/);
  assert.match(shots,
    /"undo-status", "export-status", "remember-status", "compact-status", "fork-status", "delete-status", "organise-status", "rename-status", "retry-status", "edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
});
