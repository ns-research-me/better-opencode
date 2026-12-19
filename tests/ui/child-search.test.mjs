/* Round 274 child-session content in cross-session
 * search (OpenCode parity rows 3/14): subagent child
 * transcripts were stored (round 246) but unsearchable,
 * so finding what a child actually said meant opening
 * the parent and each child by hand. Now core search
 * includes children with parent/agent linkage on every
 * hit, CLI text/JSON label them, the desktop meta line
 * labels them, and opening a child hit seeds
 * knownChildSessions so it resolves inspect-only even
 * when its parent was never opened. Children stay out
 * of the top-level list; terms never combine across
 * parent and child; stored system messages stay
 * excluded. Core/CLI behaviour is Rust-tested; here
 * the label/seeding helpers run for real and the
 * DEMO/core/CLI wiring contracts are pinned (Tauri
 * shell uncompiled on this VM — webkit2gtk/gtk).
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
const cli = read("crates/cli/src/main.rs");
const core = read("crates/core/src/sessions.rs");
const checks = read("scripts/check-ui.mjs");

const helperSrc = app.slice(
  app.indexOf("function searchHitChildLabel"),
  app.indexOf("function renderSearchResults"));

function harness() {
  const state = { knownChildSessions: new Map() };
  const make = new Function("state",
    helperSrc +
    "\nreturn { searchHitChildLabel, rememberSearchHitChild };");
  return { ...make(state), state };
}
const childHit = {
  session_id: "child1", title: "@explore: hunt",
  project_path: "/tmp/proj",
  parent_session_id: "parent1",
  parent_title: "Parser parent", agent_name: "explore",
};

test("child label names agent and parent; top-level is blank", () => {
  const h = harness();
  assert.equal(h.searchHitChildLabel(childHit),
    "subagent child · @explore · parent “Parser parent”");
  assert.equal(h.searchHitChildLabel(
    { session_id: "x", parent_session_id: null }), "");
  assert.equal(h.searchHitChildLabel(null), "");
  /* Malformed linkage never invents a parent/agent. */
  assert.equal(h.searchHitChildLabel(
    { parent_session_id: 42 }), "");
  assert.equal(h.searchHitChildLabel(
    { parent_session_id: "p", agent_name: 7, parent_title: null }),
    "subagent child · @task · parent “(parent gone)”");
});

test("opening a child hit seeds inspect-only resolution", () => {
  const h = harness();
  assert.equal(h.rememberSearchHitChild(childHit), true);
  const seeded = h.state.knownChildSessions.get("child1");
  assert.equal(seeded.parent_session_id, "parent1");
  assert.equal(seeded.agent_name, "explore");
  assert.equal(seeded.title, "@explore: hunt");
  /* A second seed never overwrites the real DTO. */
  seeded.title = "real DTO";
  assert.equal(h.rememberSearchHitChild(childHit), true);
  assert.equal(h.state.knownChildSessions.get("child1").title,
    "real DTO");
  /* Top-level / malformed hits seed nothing. */
  assert.equal(h.rememberSearchHitChild(
    { session_id: "x", parent_session_id: null }), false);
  assert.equal(h.rememberSearchHitChild(
    { parent_session_id: "p" }), false);
  assert.equal(h.state.knownChildSessions.size, 1);
});

test("DEMO search includes children labelled, list omits them", () => {
  assert.match(app, /Object\.values\(demoState\.childSessions\)\.flat\(\)/);
  assert.match(app, /parent_title: parent \? parent\.title : null/);
  assert.match(app, /m\.role !== "system"/);
  assert.match(app, /rememberSearchHitChild\(hit\);\s*\n\s*await selectSession\(hit\.session_id\)/);
  assert.match(app, /subagent child sessions included and labelled/);
  assert.match(app, /child-only phrase also found/);
  assert.match(html,
    /subagent child sessions included and labelled with their agent and parent/);
  assert.match(checks, /child search labelled stated/);
});

test("core/CLI contract: linkage fields, no parent combining", () => {
  assert.match(core, /pub parent_title: Option<String>/);
  assert.match(core, /let sessions = self\.list_all\(\)\?;/);
  assert.match(core, /search_finds_child_content_labelled_without_combining_parent/);
  assert.match(cli, /fn session_search_hit_flags/);
  assert.match(cli, /"state": if hit\.is_child\(\) \{ "child" \}/);
  assert.match(cli, /subagent child sessions\\n/);
});
