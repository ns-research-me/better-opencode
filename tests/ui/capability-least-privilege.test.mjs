/* Finding F-04: the main-window capability granted core:default,
 * core:event:default (including emit) and the JS dialog plugin's open/save
 * permissions even though ui/app.js only calls __TAURI__.core.invoke and
 * __TAURI__.event.listen, and every dialog is opened from Rust. A webview
 * compromise therefore had more plugin surface than needed. Pin least
 * privilege and the hardened CSP. */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");

test("F-04: capability grants only event listen/unlisten to the main window", () => {
  const cap = JSON.parse(read("src-tauri/capabilities/default.json"));
  assert.deepEqual(cap.windows, ["main"]);
  assert.deepEqual(cap.permissions,
    ["core:event:allow-listen", "core:event:allow-unlisten"]);
  for (const p of cap.permissions) {
    assert.ok(!p.startsWith("dialog:"), "JS dialog permissions are not needed");
    assert.ok(!p.startsWith("notification:"), "notifications stay Rust-only");
    assert.notEqual(p, "core:default", "broad core:default must not return");
    assert.ok(!p.endsWith("allow-emit") && !p.endsWith("allow-emit-to"),
      "the webview must not emit backend events");
  }
  // The UI must keep using only invoke + event.listen from the global API.
  const app = read("ui/app.js");
  const globals = [...app.matchAll(/__TAURI__\.([A-Za-z0-9_.]+)/g)]
    .map((m) => m[1]);
  const allowed = new Set(["core.invoke", "invoke", "event.listen"]);
  for (const g of globals) {
    assert.ok(allowed.has(g) || g === "core" || g === "event",
      `ui/app.js uses unexpected global API ${g}`);
  }
});

test("F-04: desktop CSP locks down scripts, objects, frames and forms", () => {
  const conf = JSON.parse(read("src-tauri/tauri.conf.json"));
  const csp = conf.app.security.csp;
  assert.match(csp, /default-src 'self'/);
  assert.match(csp, /script-src 'self'(?:;|$)/);
  assert.ok(!/script-src[^;]*'unsafe-inline'/.test(csp));
  assert.ok(!/script-src[^;]*'unsafe-eval'/.test(csp));
  assert.match(csp, /connect-src ipc: http:\/\/ipc\.localhost(?:;|$)/);
  for (const directive of ["object-src 'none'", "base-uri 'none'",
    "form-action 'none'", "frame-src 'none'", "frame-ancestors 'none'"]) {
    assert.ok(csp.includes(directive), `CSP missing ${directive}`);
  }
  assert.ok(!/https?:\/\/(?!ipc\.localhost)/.test(csp),
    "no remote origin may be allowed by the desktop CSP");
});
