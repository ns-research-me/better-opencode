/* Round 328: model `family` groups related
 * models (OpenCode Providers docs: "`family` |
 * Model family used for grouping related
 * models"). Core groups the resolved/live
 * listing, `boc models` prints a family heading
 * and JSON `model_families`, the desktop picker
 * optgroups by provider then family, DEMO stages
 * two family members around a placeholder and
 * persists nothing. No release-date sort is
 * invented; Experiential Labs is never grouped.
 * Run: node --test "tests/ui/*.test.mjs" */
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const app = readFileSync(new URL("../../ui/app.js", import.meta.url), "utf8");
const core = readFileSync(
  new URL("../../crates/core/src/provider.rs", import.meta.url), "utf8");
const types = readFileSync(
  new URL("../../crates/core/src/types.rs", import.meta.url), "utf8");
const cli = readFileSync(
  new URL("../../crates/cli/src/main.rs", import.meta.url), "utf8");
const shell = readFileSync(
  new URL("../../src-tauri/src/main.rs", import.meta.url), "utf8");
const checks = readFileSync(
  new URL("../../scripts/check-ui.mjs", import.meta.url), "utf8");

const helperSrc = app.slice(app.indexOf("function groupModelsForPicker"),
  app.indexOf("async function loadModels"));
const groupModelsForPicker = new Function(
  helperSrc + "\nreturn groupModelsForPicker;")();

test("picker groups by provider then declared family", () => {
  const models = [
    { id: "acme::acme-1", provider: "Acme", family: "acme" },
    { id: "custom::", provider: "Custom" },
    { id: "acme::solo", provider: "Acme" },
    { id: "acme::acme-2", provider: "Acme", family: "acme" },
    { id: "acme::beta-1", provider: "Acme", family: "beta" },
    { id: "acme::junk", provider: "Acme", family: "<b>x</b>" },
  ];
  const grouped = groupModelsForPicker(models);
  assert.deepEqual(grouped.map((p) => p.provider), ["Acme", "Custom"]);
  assert.deepEqual(
    grouped[0].groups.map((g) => [g.family, g.models.map((m) => m.id)]),
    [["acme", ["acme::acme-1", "acme::acme-2"]],
     [null, ["acme::solo", "acme::junk"]],
     ["beta", ["acme::beta-1"]]]);
  assert.deepEqual(groupModelsForPicker([]), []);
  assert.deepEqual(groupModelsForPicker(null), []);
});

test("core groups resolved and live listings, no date sort", () => {
  assert.match(types, /pub family: Option<String>/);
  assert.match(types, /pub release_date: Option<String>/);
  assert.match(core, /pub fn group_models_by_family/);
  assert.match(core, /pub fn model_family_groups/);
  assert.match(core, /preset\.models = group_models_by_family\(preset\.models\)/);
  assert.match(core, /Ok\(group_models_by_family\(models\)\)/);
  assert.match(core, /model_family_groups_related_models/);
  assert.match(core, /No release-date sort is applied/);
});

test("cli and shell carry the grouping", () => {
  assert.match(cli, /provider\["model_families"\]/);
  assert.match(cli, /entry\.insert\("family"/);
  assert.match(cli, /entry\.insert\("release_date"/);
  assert.match(cli, /family \{family\}:/);
  assert.match(cli, /groups related/);
  assert.match(shell, /return group_models_by_family\(out\)/);
});

test("demo stages family members; semantics stated", () => {
  assert.match(app, /id: "acme::acme-1"[^}]*family: "acme", release_date: "2026-01-15"/);
  assert.match(app, /id: "acme::acme-2"[^}]*family: "acme", release_date: "2026-02"/);
  assert.match(app, /model family groups related models/);
  assert.match(app, /group\.label = family \? provider/);
  assert.match(checks, /family picker group named/);
  assert.match(checks, /model family grouping semantics stated/);
});
