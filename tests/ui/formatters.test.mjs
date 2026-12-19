/* Round 222 formatters (OpenCode parity row 17):
 * opt-in via the "formatter" config key, built-ins
 * + custom entries run after write/edit; user/global
 * config may enable or define commands, project
 * config only tightens (disable). Core discovery/
 * execution is Rust-tested; here the DEMO state,
 * Settings render and shell/CLI wiring are pinned
 * as contract (Tauri shell uncompiled on this VM —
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
const i18n = read("ui/i18n.js");
const shell = read("src-tauri/src/main.rs");
const cli = read("crates/cli/src/main.rs");
const core = read("crates/core/src/formatters.rs");
const tools = read("crates/core/src/tools.rs");
const config = read("crates/core/src/config.rs");
const checks = read("scripts/check-ui.mjs");

test("core: off by default, project tighten-only, values never echoed", () => {
  for (const needle of [
    "only the user's own config",
    "tighten-only",
    "can only disable",
    "`environment` values are held only to",
    "values are never",
    "kill_on_drop(true)",
    "FORMAT_TIMEOUT",
    "final_extension",
    "case-sensitive",
  ]) {
    assert.ok(core.includes(needle), needle);
  }
  // Built-ins in OpenCode's registered order.
  const order = ["gofmt", "mix", "oxfmt", "prettier", "biome", "zig",
    "clang-format", "ktlint", "ruff", "air", "uv", "rubocop",
    "standardrb", "htmlbeautifier", "dart", "ocamlformat", "terraform",
    "latexindent",
    "gleam", "shfmt", "nixfmt", "rustfmt", "pint", "ormolu",
    "cljfmt", "dfmt"];
  let at = -1;
  for (const name of order) {
    const next = Math.max(
      core.indexOf(`builtin(\n            "${name}"`),
      core.indexOf(`builtin_stdin_stdout(\n            "${name}"`),
      core.indexOf(`builtin("${name}"`));
    assert.ok(next > at, `${name} in matching order`);
    at = next;
  }
});

test("tools format before the snapshot commits", () => {
  assert.ok(tools.includes("format_after_write"));
  assert.ok(tools.includes("with_formatters"));
  assert.ok(tools.includes("formatted content"));
  // Subagent children never get settings: the only
  // install sites are CLI + shell registries.
  assert.ok(cli.includes(".with_formatters(formatter_settings.clone())"));
  assert.ok(shell.includes(".with_formatters(discover_formatters(Some(&root), &state.config_dir))"));
});

test("config preserves formatter, inspection shows names only", () => {
  assert.ok(config.includes("pub formatter: Option<Value>"));
  assert.ok(config.includes('"formatter",'));
  assert.ok(config.includes("environment\n    /// values never enter the report"));
});

test("CLI formatters command + dry-run preview", () => {
  assert.ok(cli.includes("fn formatters_command"));
  assert.ok(cli.includes('Some("formatters")'));
  assert.ok(cli.includes('"formatters": {'));
  assert.ok(cli.includes("values not shown"));
});

test("DEMO state + Settings render, summaries only", () => {
  assert.ok(app.includes('enabled_by: "user"'));
  assert.ok(app.includes('name: "deno-markdown"'));
  assert.ok(app.includes('name: "biome"'));
  assert.ok(app.includes("disabled: true, builtin: true"));
  assert.ok(app.includes("environment_keys: [\"DENO_DIR\"]"));
  assert.ok(app.includes('"formatters: " + (fmt.enabled ? "enabled" : "disabled")'));
  assert.ok(app.includes("environment keys: "));
  assert.ok(app.includes('scene === "formatters"'));
  // No argv/environment values in the DEMO DTO.
  assert.ok(!app.includes("DENO_DIR="));
  assert.ok(html.includes("hooks &amp; formatters"));
  assert.ok(i18n.includes("hooks & formatters"));
  assert.ok(checks.includes("formatter summary row"));
  assert.ok(checks.includes("project tighten warning shown"));
});

test("shell DTO carries summaries, never values", () => {
  assert.ok(shell.includes("struct FormattersDto"));
  assert.ok(shell.includes("formatters: FormattersDto"));
  assert.ok(shell.includes(".map(|f| f.summary())"));
});
