/* Round 370 local-first sharing: /share mints a
 * self-contained redacted boc-share:v1: link through
 * core and copies it (nothing uploaded), /share status
 * reports mode/shares and acts mid-turn, /unshare
 * revokes in this library only (handed-out copies
 * cannot be recalled). DEMO and an older shell refuse
 * rather than sharing unredacted. Parser, status text
 * and runner exercised for real; wiring is static
 * contract; the DEMO scene exercises the real handler
 * in check-ui.mjs. Shell still uncompiled on this VM.
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const app = read("ui/app.js");
const shell = read("src-tauri/src/main.rs");
const checks = read("scripts/check-ui.mjs");

const helperSrc = app.slice(app.indexOf("function parseShareSlash"),
  app.indexOf("function renderEmptyState"));

function harness(opts = {}) {
  const state = {
    sending: !!opts.turnRunning,
    turnInFlight: !!opts.turnRunning,
    promptQueue: opts.queue || [],
    caps: { share: opts.nativeCap },
  };
  const session = opts.noSession ? null
    : { id: "s1", title: "Parser fix" };
  const toasts = [];
  const invokes = [];
  const invoke = async (cmd, args) => {
    invokes.push([cmd, args]);
    if (opts.invokeImpl) return opts.invokeImpl(cmd, args);
    throw new Error("unknown command " + cmd);
  };
  const make = new Function("state", "toast", "DEMO",
    "activeSession", "invoke", "isUnknownCommand",
    "errText", "navigator",
    helperSrc +
    "\nreturn { parseShareSlash, shareStatusText," +
    " runShareSlash, shareSession, unshareSession };");
  const api = make(state, (msg) => toasts.push(msg),
    !!opts.demo, () => session, invoke,
    (err, cmd) => String(err && err.message || err)
      .includes("unknown command " + cmd),
    (err) => String(err && err.message || err),
    { clipboard: { writeText: async (text) => {
      invokes.push(["clipboard", text]);
    } } });
  return { ...api, state, toasts, invokes };
}

test("bare/status parse; unknown refuses unrepeated", () => {
  const h = harness();
  assert.deepEqual(h.parseShareSlash("", "share"), {});
  assert.deepEqual(h.parseShareSlash("status", "share"),
    { status: true });
  assert.deepEqual(h.parseShareSlash("REPORT", "unshare"),
    { status: true });
  for (const bad of ["status please", "<redacted>", "--force"]) {
    const err = h.parseShareSlash(bad, "share").error;
    assert.match(err, /takes no argument, or status/);
    assert.match(err, /nothing was shared/);
    assert.ok(!err.includes("secret"), err);
  }
});

test("status text: local-first, redaction, unshare limits", () => {
  const h = harness();
  const text = h.shareStatusText(
    { title: "Parser fix" },
    { mode: "auto", modeSource: "user",
      activeShares: 2, revokedShares: 1 });
  assert.match(text, /Share status:/);
  assert.match(text, /boc-share:v1:/);
  assert.match(text, /Nothing is uploaded/);
  assert.match(text, /known secret shapes/);
  assert.match(text, /handed-out copies cannot be recalled/);
  assert.match(text, /automatic sharing is not applied/);
  assert.match(text, /2 active share\(s\) and 1 unshared/);
  const disabled = h.shareStatusText(
    { title: "Parser fix" }, { mode: "disabled",
      modeSource: "project (opencode.json)" });
  assert.match(disabled, /minting will refuse/);
  const demo = h.shareStatusText(
    { title: "Parser fix" }, { demo: true });
  assert.match(demo, /DEMO refuses to mint/);
  const none = h.shareStatusText(null, {});
  assert.match(none, /no session is open/);
});

test("DEMO bare share/unshare refuse, mint nothing", async () => {
  const h = harness({ demo: true });
  await h.shareSession();
  assert.match(h.toasts.at(-1), /Share refused in DEMO/);
  assert.match(h.toasts.at(-1), /nothing was minted/);
  await h.unshareSession();
  assert.match(h.toasts.at(-1), /Unshare refused in DEMO/);
  assert.equal(h.invokes.length, 0);
});

test("mint copies link, reports redaction and limits", async () => {
  const h = harness({
    invokeImpl: async (cmd) => {
      assert.equal(cmd, "create_share_link");
      return {
        share_id: "share-1", title: "Parser fix",
        message_count: 3, link: "boc-share:v1:abc",
        bundle_bytes: 900, hosted: false, mode: "manual",
        secrets_redacted: 2, paths_redacted: 1,
        system_messages_dropped: 1, reasoning_omitted: 1,
        images_omitted: 0,
      };
    },
  });
  await h.shareSession();
  assert.deepEqual(h.invokes.at(-1),
    ["clipboard", "boc-share:v1:abc"]);
  const toast = h.toasts.at(-1);
  assert.match(toast, /Share link copied/);
  assert.match(toast, /2 secret\(s\), 1 path\(s\) redacted/);
  assert.match(toast, /nothing was uploaded/);
  assert.match(toast, /anyone with the link can read it/);
  assert.equal(h.state.caps.share, true);
});

test("oversized share names the bundle route", async () => {
  const h = harness({
    invokeImpl: async () => ({
      share_id: "share-2", title: "Big", message_count: 9,
      link: null, bundle_bytes: 999999, hosted: false,
      mode: "manual", secrets_redacted: 0,
      paths_redacted: 0, system_messages_dropped: 0,
      reasoning_omitted: 0, images_omitted: 0,
    }),
  });
  await h.shareSession();
  assert.match(h.toasts.at(-1), /too large for a pasteable link/);
  assert.match(h.toasts.at(-1), /boc share create --out/);
});

test("unshare revokes locally, copies not recalled", async () => {
  const h = harness({ invokeImpl: async () => 2 });
  await h.unshareSession();
  assert.match(h.toasts.at(-1), /2 share\(s\)/);
  assert.match(h.toasts.at(-1), /cannot be recalled/);
  const none = harness({ invokeImpl: async () => 0 });
  await none.unshareSession();
  assert.match(none.toasts.at(-1), /Nothing to unshare/);
});

test("mid-turn: status acts, bare waits", async () => {
  const h = harness({ demo: true, turnRunning: true,
    queue: [{ text: "queued" }] });
  h.runShareSlash("", "share");
  assert.match(h.toasts.at(-1), /Wait for the current turn/);
  h.runShareSlash("status", "share");
  await new Promise((r) => setTimeout(r, 0));
  assert.match(h.toasts.at(-1), /Share status:/);
  assert.match(h.toasts.at(-1), /A turn is running/);
  assert.match(h.toasts.at(-1),
    /1 queued prompt is unaffected and not in any share/);
});

test("wiring: slash, palette, shell commands, scene", () => {
  assert.match(app, /"export", "share", "unshare", "help"/);
  assert.match(app, /case "share": \{/);
  assert.match(app, /case "unshare": \{/);
  assert.match(app, /Share session link \(local, redacted\)/);
  assert.match(app, /scene === "share-slash"/);
  assert.match(shell, /fn create_share_link\(/);
  assert.match(shell, /fn share_status\(/);
  assert.match(shell, /fn unshare_session\(/);
  assert.match(shell, /create_share_link,\n\s+share_status,\n\s+unshare_session,/);
  assert.match(checks, /scene=share-slash/);
});
