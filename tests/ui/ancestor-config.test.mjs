/* Round 302 ancestor merged-config keys (OpenCode
 * parity rows 5/6/17): opening a monorepo package
 * merges the repo root's opencode.json keys —
 * git-bounded chain, farthest-first, nearest wins
 * for default_agent, project tighten-only at every
 * distance, trusted-only keys warn + ignore,
 * sources named by distance. Core behaviour is
 * Rust-tested; here the DEMO staging and wiring
 * are pinned as contract (Tauri shell uncompiled
 * on this VM — webkit2gtk/gtk).
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const app = read("ui/app.js");
const corePaths = read("crates/core/src/paths.rs");
const coreMerged = read("crates/core/src/merged_config.rs");
const coreFormatters = read("crates/core/src/formatters.rs");
const coreInstructions = read("crates/core/src/instructions.rs");
const coreSkills = read("crates/core/src/skills.rs");
const checks = read("scripts/check-ui.mjs");

test("core: merged config + formatters walk the ancestor chain", () => {
  assert.ok(corePaths.includes("project_config_source"));
  assert.ok(corePaths.includes('"../".repeat(depth)'));
  for (const needle of [
    "ancestor_config_keys_merge_tighten_only_nearest_wins",
    "ancestor_config_symlink_escape_is_named_and_skipped",
    "project_chain_dirs(project_root)",
    "default_agent_candidates",
  ]) {
    assert.ok(coreMerged.includes(needle), needle);
  }
  assert.ok(coreFormatters.includes("ancestor_formatter_config_tightens_only"));
  assert.ok(coreFormatters.includes("project_chain_dirs(root)"));
  /* Ancestor instructions/skills entries carry
   * their own base directory, confined there. */
  assert.ok(coreInstructions.includes(
    "ancestor_configured_entry_resolves_in_ancestor_tree"));
  assert.ok(coreSkills.includes(
    "ancestor_configured_skills_dir_resolves_in_ancestor_tree"));
  /* The round-301 "merged-config keys not merged
   * yet" limit is gone from the agents doc. */
  const coreAgents = read("crates/core/src/agents.rs");
  assert.ok(!coreAgents.includes("are not merged yet"));
});

test("DEMO stages ancestor merged layers, labelled, persists nothing", () => {
  const demo = app.slice(app.indexOf("merged_config: {"),
    app.indexOf("/* Round 226: the merged config default model"));
  assert.ok(demo.includes(
    'source: "ancestor project (../../opencode.json)"'));
  assert.ok(demo.includes('entries: ["REPO.md"]'));
  assert.ok(demo.includes('entries: ["./repo-skills"]'));
  assert.ok(demo.includes(
    "ancestor project (../../opencode.json): shell in project config is ignored (DEMO)"));
});

test("DEMO checks pin ancestor merged-config layers", () => {
  for (const needle of [
    "ancestor permission layer stated",
    "ancestor instructions layer stated",
    "ancestor skills layer stated",
    "ancestor shell warning shown",
  ]) {
    assert.ok(checks.includes(needle), needle);
  }
});
