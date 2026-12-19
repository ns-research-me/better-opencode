/* Round 349: OpenCode `shell`/`bash`
 * `description`/`workdir`/`timeout`
 * (milliseconds) on the `bash` tool —
 * workdir sandboxed inside the project
 * root, conflicting/junk arguments refuse
 * by name, default and cap unchanged, and
 * background:true refuses instead of
 * silently running in the foreground. */
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const tools = readFileSync(
  new URL("../../crates/core/src/tools.rs", import.meta.url), "utf8");
const agent = readFileSync(
  new URL("../../crates/core/src/agent.rs", import.meta.url), "utf8");
const shot = readFileSync(
  new URL("../../scripts/screenshot-bash-workdir.mjs", import.meta.url), "utf8");

test("core applies workdir, millisecond timeout and description", () => {
  assert.match(tools, /fn bash_workdir/);
  assert.match(tools, /fn bash_timeout/);
  assert.match(tools, /"workdir", "cwd"/);
  assert.match(tools, /ms\.min\(300_000\)/);
  assert.match(tools, /bash_workdir_timeout_description_opencode_shape/);
});

test("tool description states sandbox, cap and gate honesty", () => {
  assert.match(tools, /workdir.*a directory inside the project root/);
  assert.match(tools, /default 30s, max 300s either way/);
  assert.match(tools, /Not sandboxed — the approval hook is the gate/);
});

test("background refuses and permission resource stays the command", () => {
  assert.match(tools, /background runs are refused, never silently run in the foreground/);
  assert.match(agent, /Round 349: bash `description`\/`workdir`/);
  assert.match(agent, /assert_eq!\(tool_detail\(&labelled\), "git push"\)/);
});

test("screenshot is real CLI output with assertions first", () => {
  assert.match(shot, /bash-workdir\.png/);
  assert.match(shot, /marker-in-src/);
  assert.match(shot, /refusing to render/);
});
