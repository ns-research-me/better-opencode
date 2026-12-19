/* Round 259 MCP watched-update OS notification: round 258
 * made polling background, but a watched update while the
 * window was away only toasted in-app — no OS notification.
 * Now a SEPARATE opt-in (boc.notifyMcpUpdates, off by
 * default; turn-complete consent does not imply it) posts
 * one fixed generic OS notification per poll batch while
 * hidden/unfocused, coalesced to at most one per 30s.
 * Only the kind crosses the bridge — server name/URI are
 * server-supplied and never leave the app; list_changed
 * refreshes do not notify. Parser/status/gate exercised
 * for real; wiring is static contract; the DEMO scene
 * copy is asserted in check-ui.mjs. Shell uncompiled on
 * this VM (webkit2gtk/gtk) — rustfmt/parse-checked only.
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
const shell = read("src-tauri/src/main.rs");

const helperSrc = app.slice(app.indexOf("function parseNotifySlash"),
  app.indexOf("/* The one setter, shared by the Settings checkbox"));
const make = new Function(helperSrc +
  "\nreturn { parseNotifySlash, mcpNotifyStatusText," +
  " mcpUpdateNotificationDue, MCP_NOTIFY_MIN_INTERVAL_MS };");
const n = make();

test("parser: /notify mcp verbs, turn verbs unchanged", () => {
  assert.deepEqual(n.parseNotifySlash("mcp"),
    { action: "mcp-status" });
  assert.deepEqual(n.parseNotifySlash("mcp status"),
    { action: "mcp-status" });
  assert.deepEqual(n.parseNotifySlash("MCP ON"),
    { action: "mcp-on" });
  assert.deepEqual(n.parseNotifySlash("mcp enable"),
    { action: "mcp-on" });
  assert.deepEqual(n.parseNotifySlash("mcp off"),
    { action: "mcp-off" });
  assert.deepEqual(n.parseNotifySlash("mcp disable"),
    { action: "mcp-off" });
  assert.deepEqual(n.parseNotifySlash("on"), { action: "on" });
  assert.deepEqual(n.parseNotifySlash("test"),
    { action: "test" });
});

test("parser: mcp test/extra/unknown refuse unrepeated", () => {
  for (const arg of ["mcp test", "mcp on now",
                     "mcp frobnicate-secret", "mcp on off"]) {
    const err = n.parseNotifySlash(arg).error;
    assert.ok(err, arg);
    assert.match(err, /Nothing was changed/);
    assert.match(err, /no notification was sent/);
    assert.ok(!err.includes("secret"), "verb not echoed");
    assert.ok(!err.includes("frobnicate"));
  }
});

test("status text names separate opt-in and limits", () => {
  const off = n.mcpNotifyStatusText(false, { demo: false });
  assert.match(off, /MCP watched-update notification is off/);
  assert.match(off, /the default/);
  assert.match(off, /\/notify mcp on/);
  assert.match(off, /only toast in-app/);
  const on = n.mcpNotifyStatusText(true, { demo: false });
  assert.match(on, /notification is on/);
  assert.match(on, /hidden or unfocused/);
  assert.match(on, /fixed, generic OS notification/);
  assert.match(on, /server name and resource URI never leave/);
  assert.match(on, /list_changed refreshes do not notify/);
  assert.match(on, /at most one notification per 30 seconds/);
  assert.match(on, /spammy server cannot flood/);
  assert.match(on, /\/notify mcp off/);
  const demo = n.mcpNotifyStatusText(true, { demo: true });
  assert.match(demo, /DEMO: simulated/);
  assert.match(demo, /nothing is persisted/);
});

test("gate: opt-in, away, watched, 30s coalescing", () => {
  const due = n.mcpUpdateNotificationDue;
  assert.equal(n.MCP_NOTIFY_MIN_INTERVAL_MS, 30000);
  assert.equal(due(true, true, 1, 100000, 0), true);
  assert.equal(due(false, true, 1, 100000, 0), false);
  assert.equal(due(true, false, 1, 100000, 0), false);
  assert.equal(due(true, true, 0, 100000, 0), false);
  /* Inside the window: coalesced away, however many. */
  assert.equal(due(true, true, 50, 129999, 100000), false);
  assert.equal(due(true, true, 1, 130000, 100000), true);
});

test("wiring: separate storage, one setter, batch coalesce", () => {
  assert.match(app,
    /notifyMcpUpdates: storageGet\("boc\.notifyMcpUpdates"\) === "1"/);
  assert.match(app, /function setNotifyMcpUpdates\(/);
  assert.match(app, /function maybeNotifyMcpUpdate\(/);
  assert.match(app,
    /\$\("notify-mcp-updates"\)\.addEventListener\("change"/);
  assert.match(app, /setNotifyMcpUpdates\(!state\.notifyMcpUpdates, true\)/);
  /* Poll counts watched across the batch, notifies once. */
  assert.match(app, /let watchedUpdates = 0;/);
  assert.match(app, /watchedUpdates\+\+;/);
  assert.match(app, /await maybeNotifyMcpUpdate\(watchedUpdates\);/);
  /* Only the kind crosses; no uri/name in the invoke. */
  assert.match(app, /sendDesktopNotification\("mcp-update"\)/);
  assert.doesNotMatch(app,
    /notify_turn_complete", \{[^}]*uri/);
  /* DEMO persists nothing for this opt-in either. */
  assert.match(app,
    /if \(!DEMO\) \{\s*storageSet\("boc\.notifyMcpUpdates"/);
});

test("Settings, palette, slash description, shell copy", () => {
  assert.match(html, /id="notify-mcp-updates"/);
  assert.match(html, /id="notify-mcp-status"/);
  assert.match(html, /separate opt-in, also off by default/);
  assert.match(html, /\/notify mcp \[status\|on\|off\]/);
  assert.match(html, /at most one notification\s+per 30 seconds/);
  assert.match(app, /MCP watched-update notification status/);
  assert.match(app, /notify: "Notifications/);
  /* Shell: fixed generic copy for the new kind, and the
   * unknown-kind error no longer echoes its input. */
  assert.match(shell, /"mcp-update" => Some\(\(\s*"Watched resource updated"/);
  assert.match(shell, /An MCP resource you are watching changed\./);
  assert.doesNotMatch(shell, /unknown notification kind: \{kind\}/);
});
