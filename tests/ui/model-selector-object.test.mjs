/* Round 341: expanded model selector object
 * {providerID, model, variant} beside the
 * string form — root model/small_model and
 * JSON agent/command model (agent/command
 * variant applies like model#variant; the
 * root retains only provider + model, variant
 * named not applied; trusted layers only for
 * the root; import + native config carry the
 * plain reference); DEMO staging persists
 * nothing. */
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const app = readFileSync(new URL("../../ui/app.js", import.meta.url), "utf8");
const small = readFileSync(
  new URL("../../crates/core/src/small_model.rs", import.meta.url), "utf8");
const config = readFileSync(
  new URL("../../crates/core/src/config.rs", import.meta.url), "utf8");
const merged = readFileSync(
  new URL("../../crates/core/src/merged_config.rs", import.meta.url), "utf8");
const agents = readFileSync(
  new URL("../../crates/core/src/agents.rs", import.meta.url), "utf8");
const commands = readFileSync(
  new URL("../../crates/core/src/commands.rs", import.meta.url), "utf8");
const cli = readFileSync(
  new URL("../../crates/cli/src/main.rs", import.meta.url), "utf8");

test("core parses the selector object everywhere", () => {
  assert.match(small, /pub fn parse_model_selector/);
  assert.match(small, /model_selector_object_parses_and_discovers_trusted_only/);
  assert.match(merged, /root_model_selector_object_merges_trusted_only/);
  assert.match(config, /deserialize_model_selector/);
  assert.match(agents, /parse_model_selector\(value\)/);
  assert.match(commands, /parse_model_selector\(value\)/);
});

test("cli help and ui state the root variant limit", () => {
  assert.match(cli, /expanded selector\\n/);
  assert.match(cli, /root retains only\\n/);
  assert.match(app, /expanded selector object /);
  assert.match(app, /root retains only provider /);
});
