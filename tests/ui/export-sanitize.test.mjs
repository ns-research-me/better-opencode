/* Round 359 sanitized session export (OpenCode parity
 * row 14/44): `boc sessions export <id> --sanitize`
 * redacts transcript/file data (title, paths, message/
 * reasoning/tool text, tool arguments, images, tasks,
 * summary) keeping structure only, marks JSON
 * `"sanitized": true`, and import refuses it. Core/CLI
 * behaviour is Rust-tested; here the contract is pinned.
 * Round 361: the desktop form — /export [--sanitize]
 * [markdown|json] [--sanitize] through the shell's
 * export_session sanitize arg, reusing core's exact
 * export_from_store_with_options. DEMO and the
 * older-shell download cannot run core, so they refuse
 * a sanitized request downloading nothing (never an
 * unsanitized fallback). Parser/status/runner are
 * exercised for real by extraction; shell wiring is
 * static contract (shell uncompiled on this VM —
 * webkit2gtk/gtk missing); the DEMO scene exercises
 * the real handler in check-ui.mjs.
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const cli = read("crates/cli/src/main.rs");
const core = read("crates/core/src/export.rs");
const completions = read("crates/core/src/completions.rs");
const app = read("ui/app.js");
const html = read("ui/index.html");
const shell = read("src-tauri/src/main.rs");
const shots = read("scripts/screenshots.mjs");
const checks = read("scripts/check-ui.mjs");

const helperSrc = app.slice(app.indexOf("function parseExportSlash"),
  app.indexOf("function mdFence"));

function harness(opts = {}) {
  const state = {
    sending: !!opts.turnRunning,
    turnInFlight: !!opts.turnRunning,
    promptQueue: opts.queue || [],
    caps: { exportSession: opts.nativeCap },
  };
  const session = { id: "s1", title: "Parser fix" };
  const toasts = [];
  const exported = [];
  const make = new Function("state", "toast", "DEMO",
    "activeSession", "exportSession", "sessionProjectPath",
    helperSrc +
    "\nreturn { parseExportSlash, exportStatusText," +
    " runExportSlash };");
  const api = make(state, (msg) => toasts.push(msg),
    !!opts.demo, () => session,
    (format, sanitize) => exported.push([format, sanitize]),
    (s) => (s && s.project_path) || null);
  return { ...api, state, toasts, exported };
}

test("core: redaction keeps structure, import refuses sanitized", () => {
  for (const needle of [
    "pub fn export_from_store_with_options",
    "fn sanitize_export_parts",
    "[redacted title]",
    "image(s) omitted",
    "sanitized session export cannot be imported",
    "sanitized_export_redacts_transcript_and_refuses_import",
  ]) {
    assert.ok(core.includes(needle), needle);
  }
});

test("CLI: --sanitize shape, report, help", () => {
  for (const needle of [
    "boc sessions export <id> [--format markdown|json] [--sanitize]",
    "redacts transcript/file",
    '"sanitized": parsed.sanitize',
    "sessions_export_sanitize_args_help_and_completions",
  ]) {
    assert.ok(cli.includes(needle), needle);
  }
});

test("completions spec carries export --sanitize", () => {
  assert.ok(completions.includes('flag("--sanitize")'));
});

test("round 361 parser: flag either side, bare is Markdown", () => {
  const h = harness();
  assert.deepEqual(h.parseExportSlash("--sanitize"),
    { format: "markdown", sanitize: true });
  assert.deepEqual(h.parseExportSlash("json --sanitize"),
    { format: "json", sanitize: true });
  assert.deepEqual(h.parseExportSlash("--sanitize json"),
    { format: "json", sanitize: true });
  assert.deepEqual(h.parseExportSlash(".md --SANITIZE"),
    { format: "markdown", sanitize: true });
  /* Unsanitized shape is the old one exactly. */
  assert.deepEqual(h.parseExportSlash(""),
    { format: "markdown" });
  assert.deepEqual(h.parseExportSlash("json"),
    { format: "json" });
  assert.deepEqual(h.parseExportSlash("status"),
    { status: true });
});

test("round 361 parser: duplicate/status/junk refuse unrepeated", () => {
  const h = harness();
  const dup = h.parseExportSlash("--sanitize --sanitize").error;
  assert.match(dup, /takes --sanitize once/);
  assert.match(dup, /nothing was exported/);
  for (const bad of ["status --sanitize", "report --sanitize",
      "json markdown --sanitize", "--sanitize=true",
      "--redact", "json sk-not-a-flag --sanitize"]) {
    const err = h.parseExportSlash(bad).error;
    assert.ok(err, bad);
    assert.match(err, /nothing was exported/, bad);
    assert.ok(!err.includes("sk-not-a-flag"),
      "argument must not be repeated");
  }
});

test("round 361 runner: sanitized forms export, mid-turn waits", () => {
  const h = harness();
  h.runExportSlash("--sanitize");
  h.runExportSlash("json --sanitize");
  h.runExportSlash("");
  assert.deepEqual(h.exported, [["markdown", true],
    ["json", true], ["markdown", false]]);
  const mid = harness({ turnRunning: true, queue: [{}] });
  mid.runExportSlash("json --sanitize");
  assert.match(mid.toasts.at(-1),
    /Wait for the current turn to finish/);
  assert.deepEqual(mid.exported, []);
  mid.runExportSlash("status");
  assert.match(mid.toasts.at(-1),
    /--sanitize forms wait until it finishes/);
  assert.match(mid.toasts.at(-1),
    /redacts transcript\/file data keeping structure/);
});

test("round 361 status: DEMO/fallback sanitize limits honest", () => {
  const h = harness();
  const demo = h.exportStatusText({ title: "T" }, { demo: true });
  assert.match(demo, /--sanitize refuses in DEMO/);
  assert.match(demo, /downloads nothing/);
  assert.match(demo, /boc sessions export --sanitize/);
  const fallback = h.exportStatusText({ title: "T" },
    { nativeCap: false });
  assert.match(fallback, /--sanitize refuses on this build/);
  assert.match(fallback, /unsanitized/);
  const native = h.exportStatusText({ title: "T" },
    { nativeCap: true });
  assert.match(native, /Adding --sanitize \(either side/);
  assert.match(native, /import refuses it/);
});

test("round 361 shell: core sanitize exactly, redacted name/title", () => {
  for (const needle of [
    "export_from_store_with_options",
    "sanitize: Option<bool>",
    "let sanitize = sanitize.unwrap_or(false);",
    "sanitized: bool,",
    "sanitized: sanitize,",
    '"Export sanitized session"',
    "-sanitized.",
    "suggested file name built from the redacted title",
  ]) {
    assert.ok(shell.includes(needle), needle);
  }
  /* The unsanitized core entry point is no longer what
   * the shell calls; one code path, sanitize flag only. */
  assert.ok(!shell.includes("export_from_store(&state.store"),
    "shell must use the options entry point");
});

test("round 361 UI: native-only, never unsanitized fallback", () => {
  for (const needle of [
    "Sanitized export refused ",
    "nothing was downloaded rather than ",
    "if (redacted) args.sanitize = true;",
    '"Export session sanitized (Markdown)"',
    '"Export session sanitized (JSON)"',
    '"/export --sanitize", () => exportSession("markdown", true)',
    '"/export json --sanitize", () => exportSession("json", true)',
    "res.title || \"[redacted title]\"",
    "summary was redacted ",
    "scene === \"export-sanitize-desktop\"",
    'runBuiltinSlash("/export json --sanitize")',
  ]) {
    assert.ok(app.includes(needle), needle);
  }
  assert.match(html,
    /<kbd>\/export \[status\|markdown\|json\] \[--sanitize\]<\/kbd>/);
  assert.match(html, /refuses and downloads nothing, never/);
  assert.match(shots, /"export-format", "export-sanitize-desktop", "new-title"/);
  assert.match(checks, /scene=export-sanitize-desktop/);
});
