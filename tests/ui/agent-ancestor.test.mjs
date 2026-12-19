/* Round 301 ancestor discovery (OpenCode parity
 * rows 2/3/4/6/20): opening a monorepo package
 * finds the repo root's .opencode agents,
 * commands and skills — git-bounded chain,
 * nearest wins, project tighten-only, symlink
 * escape named and skipped. Core behaviour is
 * Rust-tested; here the DEMO staging runs for
 * real and the wiring is pinned as contract
 * (Tauri shell uncompiled on this VM —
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
const corePaths = read("crates/core/src/paths.rs");
const coreAgents = read("crates/core/src/agents.rs");
const coreCommands = read("crates/core/src/commands.rs");
const coreSkills = read("crates/core/src/skills.rs");
const checks = read("scripts/check-ui.mjs");

test("core: git-bounded chain shared by agents/commands/skills", () => {
  for (const needle of [
    "project_chain_dirs",
    "MAX_PROJECT_ANCESTORS",
    "canonical_within",
    "project_chain_walks_to_git_boundary_nearest_first",
    "project_chain_without_git_boundary_is_root_only",
  ]) {
    assert.ok(corePaths.includes(needle), needle);
  }
  for (const [src, needle] of [
    [coreAgents, "ancestor_agents_load_nearest_wins_tighten_only"],
    [coreAgents, "ancestor_agents_need_git_boundary"],
    [coreAgents, "ancestor_agent_symlink_escape_is_named_and_skipped"],
    [coreAgents, "outside the checkout"],
    [coreCommands, "ancestor_commands_load_nearest_wins"],
    [coreSkills, "ancestor_skills_load_nearest_wins"],
  ]) {
    assert.ok(src.includes(needle), needle);
    assert.ok(src.includes("project_chain_dirs"), needle);
  }
  /* The round-300 "ancestors not walked" limit is gone. */
  assert.ok(!coreAgents.includes(
    "Ancestor `.opencode` directories above\n//! the project root are still not walked"));
});

test("DEMO stages repo-helper ancestor, labelled, persists nothing", () => {
  const demo = app.slice(app.indexOf("const DEMO_AGENTS"),
    app.indexOf("/* DEMO project context"));
  assert.ok(demo.includes('name: "repo-helper"'));
  assert.ok(demo.includes(
    "ancestor .opencode/agents at the git root (DEMO)"));
  assert.ok(demo.includes(
    "~/projects/.opencode/agents/repo-helper.md (DEMO)"));
  /* Project root stays the package below the ancestor. */
  assert.ok(demo.includes('project_root: "~/projects/parser (DEMO)"'));
});

test("CLI help + DEMO checks pin ancestor discovery", () => {
  assert.ok(cli.includes("ancestors to the git root"));
  assert.ok(checks.includes("ancestor agent offered"));
  assert.ok(checks.includes(
    "ancestor agent source path is the ancestor file"));
});
