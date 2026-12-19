/* Round 176 init status mid-turn: drafting a
 * starter AGENTS.md existed since round 85, but
 * asking what bare /init would do (which folder,
 * whether a project-root instruction file already
 * makes it refuse, whether this build can draft
 * at all) meant just running it, and typed
 * mid-turn every form refused to queue. Now
 * status/report report that from the loaded
 * listing and scan and write nothing, acting
 * immediately mid-turn as a labelled snapshot;
 * drafting is unchanged and waits. Parser, status
 * text and runner exercised for real; wiring is
 * static contract; the DEMO scene exercises the
 * real handler in check-ui.mjs. UI-only: no
 * core/CLI/shell change (shell still uncompiled
 * on this VM — missing webkit2gtk/gtk).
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

const helperSrc = app.slice(app.indexOf("function parseInitSlash"),
  app.indexOf("/* Session export"));

function harness(opts = {}) {
  const session = opts.noSession ? null : {
    id: "s1", title: "Parser hunt",
    project_path: opts.projectPath === undefined
      ? "/tmp/parser" : opts.projectPath,
  };
  const state = {
    sending: !!opts.turnRunning,
    turnInFlight: !!opts.turnRunning,
    pendingPermission: !!opts.pendingPermission,
    activeSessionId: session ? session.id : null,
    promptQueue: opts.queue || [],
    projectContext: opts.ctx === undefined ? {
      project_root: "/tmp/parser",
      instructions: [
        { path: "/tmp/parser/AGENTS.md", scope: "project",
          preview: "secret body" },
        { path: "/home/u/AGENTS.md", scope: "user" },
      ],
    } : opts.ctx,
    caps: {
      projectContext: opts.contextCap === undefined
        ? null : opts.contextCap,
      initProject: opts.initCap === undefined
        ? null : opts.initCap,
    },
  };
  const toasts = [];
  const invoked = [];
  const make = new Function("state", "toast", "DEMO",
    "activeSession", "sessionProjectPath", "invoke",
    "isUnknownCommand", "errText",
    helperSrc +
    "\nreturn { parseInitSlash, initStatusText," +
    " runInitSlash };");
  const api = make(state, (msg) => toasts.push(msg),
    !!opts.demo, () => session,
    (s) => (s ? s.project_path || null : null),
    async (cmd, args) => {
      invoked.push([cmd, args]);
      if (opts.invokeError) throw opts.invokeError;
      return opts.invokeResult || {
        path: "/tmp/parser/AGENTS.md",
        detected: ["Rust (Cargo.toml)"],
        simulated: !!opts.demo,
      };
    },
    (err, cmd) => String(err && err.message || err)
      .includes("unknown command " + cmd),
    (err) => String(err && err.message || err));
  return { ...api, state, session, toasts, invoked };
}

test("bare form unchanged; status/report join", () => {
  const h = harness();
  assert.deepEqual(h.parseInitSlash(""), { status: false });
  assert.deepEqual(h.parseInitSlash("status"),
    { status: true });
  assert.deepEqual(h.parseInitSlash("REPORT"),
    { status: true });
});

test("other arguments refuse unrepeated, scan nothing", () => {
  const h = harness();
  for (const bad of ["status please", "--force",
      "/tmp/other", "frobnicate-secret"]) {
    const err = h.parseInitSlash(bad).error;
    assert.match(err, /takes no argument except status/);
    assert.match(err, /Nothing was scanned or written/);
    assert.match(err, /boc init in a terminal/);
    /* --force is named in the guidance itself,
     * not echoed; the rest must not appear. */
    if (bad !== "--force") {
      assert.ok(!err.includes(bad), bad);
    }
  }
});

test("status names the draft and the root refusal", () => {
  const h = harness();
  const text = h.initStatusText(h.state.projectContext,
    { projectPath: "/tmp/parser" });
  assert.match(text, /Init status: bare \/init would draft/);
  assert.match(text, /starter AGENTS\.md in this session's project folder \/tmp\/parser/);
  assert.match(text, /deterministic local scan/);
  assert.match(text, /no model is contacted, no command is run/);
  assert.match(text, /no file body is copied/);
  assert.match(text, /Create-new only/);
  assert.match(text, /symlinked AGENTS\.md is never followed/);
  assert.match(text, /no --force or other-folder form/);
  assert.match(text, /2 instruction files \(1 project, 0 ancestor, 1 user\)/);
  assert.match(text, /project-root AGENTS\.md is in that listing/);
  assert.match(text, /would refuse rather than overwrite or shadow it/);
  assert.match(text, /scanned and wrote nothing/);
  assert.ok(!text.includes("secret body"));
  assert.ok(!text.includes("/home/u/AGENTS.md"));
  assert.ok(!text.includes("Snapshot only"));
});

test("CLAUDE.md root, and no root file, stated honestly", () => {
  const h = harness();
  const claude = h.initStatusText({
    project_root: "/tmp/parser",
    instructions: [{ path: "/tmp/parser/CLAUDE.md",
      scope: "project" }],
  }, {});
  assert.match(claude, /project-root CLAUDE\.md is in that listing/);
  const none = h.initStatusText({
    project_root: "/tmp/parser",
    instructions: [{ path: "/home/u/AGENTS.md",
      scope: "user" }],
  }, {});
  assert.match(none, /No project-root AGENTS\.md or CLAUDE\.md/);
  assert.match(none, /nothing loaded here blocks bare \/init/);
  assert.match(none, /status scanned nothing/);
  assert.match(none, /listing may be stale/);
  assert.match(none, /broken or symlinked/);
});

test("unloaded and unavailable listings claim no count", () => {
  const h = harness();
  const unloaded = h.initStatusText(null, {});
  assert.match(unloaded, /listing is not loaded yet/);
  assert.match(unloaded, /claims no instruction-file count/);
  const unavailable = h.initStatusText(null,
    { unavailable: true });
  assert.match(unavailable, /listing is unavailable/);
  assert.match(unavailable, /not the same as none existing/);
});

test("no bound folder: unnamed, not guessed", () => {
  const h = harness();
  const text = h.initStatusText(null, { projectPath: null });
  assert.match(text, /shell's current project folder/);
  assert.match(text, /status does not read it, so it does not name it/);
});

test("cap: demo, absent and unprobed never claimed", () => {
  const h = harness();
  assert.match(h.initStatusText(null, { demo: true }),
    /DEMO: drafting here is simulated/);
  assert.match(h.initStatusText(null, { initCap: false }),
    /cannot draft AGENTS\.md yet \(no init_project_instructions command\)/);
  assert.match(h.initStatusText(null, { initCap: null }),
    /not probed yet, so status does not claim/);
  assert.ok(!h.initStatusText(null, { initCap: true })
    .includes("init_project_instructions"));
});

test("mid-turn snapshot, queue and permission", () => {
  const h = harness();
  const text = h.initStatusText(null, {
    turnRunning: true, queued: 2,
    permissionWaiting: true,
  });
  assert.match(text, /Snapshot only: a turn is running/);
  assert.match(text, /drafting waits until then/);
  assert.match(text, /2 queued prompts are unaffected/);
  assert.match(text, /does not answer it/);
});

test("runner: status scans and writes nothing", async () => {
  const h = harness();
  assert.equal(await h.runInitSlash("status"), true);
  assert.equal(h.invoked.length, 0);
  assert.match(h.toasts[0], /Init status:/);
  assert.match(h.toasts[0], /scanned and wrote nothing/);
});

test("runner: status acts mid-turn; drafting waits", async () => {
  const h = harness({ turnRunning: true,
    queue: [{ sessionId: "s1" }, { sessionId: "other" }] });
  assert.equal(await h.runInitSlash("report"), true);
  assert.match(h.toasts[0], /Snapshot only/);
  assert.match(h.toasts[0], /1 queued prompt is unaffected/);
  assert.equal(await h.runInitSlash(""), false);
  assert.match(h.toasts[1], /Wait for the current turn/);
  assert.match(h.toasts[1], /\/init status reports/);
  assert.equal(h.invoked.length, 0);
});

test("runner: bare still drafts and probes the cap", async () => {
  const h = harness();
  assert.equal(await h.runInitSlash(""), true);
  assert.deepEqual(h.invoked,
    [["init_project_instructions", { sessionId: "s1" }]]);
  assert.equal(h.state.caps.initProject, true);
  assert.match(h.toasts[0], /Created \/tmp\/parser\/AGENTS\.md/);
  assert.match(h.toasts[0], /verify each command/);
});

test("runner: absent command and bad argument refuse", async () => {
  const absent = harness({
    invokeError: new Error(
      "unknown command init_project_instructions") });
  assert.equal(await absent.runInitSlash(""), false);
  assert.equal(absent.state.caps.initProject, false);
  assert.match(absent.toasts[0],
    /cannot draft AGENTS\.md yet/);
  const bad = harness();
  assert.equal(
    await bad.runInitSlash("frobnicate-secret"), false);
  assert.ok(!bad.toasts[0].includes("frobnicate-secret"));
  assert.equal(bad.invoked.length, 0);
});

test("slash, palette, autocomplete, Settings, DEMO wiring", () => {
  assert.match(app, /case "init": \{/);
  assert.match(app, /runInitSlash\(rest\)/);
  assert.match(app, /init: "Draft a starter AGENTS\.md/);
  assert.match(app, /status reports what bare \/init would do/);
  assert.match(app, /"Init status \(change nothing\)"/);
  assert.match(app, /"Draft starter AGENTS\.md"/);
  assert.match(app, /"\/init status"/);
  /* Mid-turn path: status acts, drafting waits, custom wins. */
  assert.match(app, /Round 176: \/init status/);
  assert.match(app, /Drafting AGENTS\.md waits for this /);
  assert.match(app, /initProject: null,/);
  assert.match(html, /<kbd>\/init \[status\]<\/kbd>/);
  assert.match(html, /and \/init status and \/update status and \/updates report and bare \/update and \/setup status and \/wizard report and \/search status and searching itself and \/help status and opening help itself and \/plan status, bare \/plan and a \/plan prompt queued under Plan \(same for \/build\) and \/stop status and \/shell status; every other built-in waits/);
  assert.match(app, /scene === "init-status"/);
  assert.match(shots,
    /"edit-status", "new-status", "init-status", "update-status", "setup-status", "search-status", "help-status", "plan-status", "stop-status", "shell-slash", "zoom-slash", "wrap-slash", "follow-slash", "density-slash", "width-slash", "motion-slash", "contrast-slash", "sendkey-slash", "linenumbers-slash", "tabsize-slash", "spellcheck-slash", "autocorrect-slash", "autocomplete-slash", "fontsize-slash", "lineheight-slash", "font-slash", "paragraph-slash", "codesize-slash", "headings-slash", "blockquote", "table", "emphasis", "tasklist", "divider", "autolink", "nestedlist", "footnote", "reflink", "linkdest", "codespan", "codefence", "indentcode"\]/);
  assert.match(checks, /scene=init-status/);
  assert.match(checks, /init status verbs did not fail/);
});
