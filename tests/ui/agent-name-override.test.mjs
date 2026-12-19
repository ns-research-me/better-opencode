/* Round 298 agent `name:` frontmatter ID override
 * (OpenCode parity row 2): a valid Markdown
 * frontmatter `name:` sets the agent ID instead of
 * the file-name-derived one; invalid values warn by
 * key only and override nothing; trust follows the
 * source, never the chosen ID. Core parsing and
 * discovery are Rust-tested; here the DEMO staging
 * and the core/CLI/shell wiring are pinned as
 * contract (Tauri shell uncompiled on this VM —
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
const cli = read("crates/cli/src/main.rs");
const coreAgents = read("crates/core/src/agents.rs");
const checks = read("scripts/check-ui.mjs");

test("core: name override validates, falls back, keys discovery", () => {
  for (const needle of [
    "name_override",
    "effective_name",
    "ignored name value",
    "the path is the agent ID",
    "frontmatter 'name' overrides it",
    "by_name.entry(agent.name.clone()).or_insert(agent)",
    "the name override is Markdown frontmatter only",
    "name_frontmatter_overrides_id_safely",
    "name_override_discovery_precedence",
  ]) {
    assert.ok(coreAgents.includes(needle), needle);
  }
  /* The old ignore-warning is gone. */
  assert.ok(!coreAgents.includes(
    "frontmatter 'name' is ignored"));
});

test("DEMO stages docs-writer as explainer.md's name ID, labelled", () => {
  const demo = app.slice(app.indexOf("const DEMO_AGENTS"),
    app.indexOf("/* DEMO project context"));
  assert.ok(demo.includes('name: "docs-writer"'));
  assert.ok(demo.includes(
    "name: docs-writer in explainer.md (DEMO)"));
  assert.ok(demo.includes(
    "~/.config/opencode/agents/explainer.md (DEMO)"));
  assert.ok(!demo.includes("agents/docs-writer.md"));
});

test("CLI listing shows ID beside real source path; checks pin DEMO", () => {
  /* `boc agents` prints agent.name, then the real
   * source_path under it — a renamed agent's file
   * is never hidden. */
  assert.ok(cli.includes("agent.source_path"));
  assert.ok(checks.includes("docs-writer agent offered"));
  assert.ok(checks.includes("name override description labelled DEMO"));
});
