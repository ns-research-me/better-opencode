/* Round 253 desktop live MCP for installed servers
 * (OpenCode parity row 10): a server added with
 * `boc mcp add`, imported, or named in a trusted
 * OpenCode layer auto-connected in CLI chat but the
 * desktop could only connect catalog entries. Now
 * installed non-catalog servers are cards beside the
 * catalog and connect/disconnect through the same
 * live map. Core behaviour is Rust-tested; here the
 * DEMO data and wiring contracts are pinned (Tauri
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
const shell = read("src-tauri/src/main.rs");
const mcp = read("crates/core/src/mcp.rs");
const checks = read("scripts/check-ui.mjs");

test("DEMO card mirrors the shell DTO, labelled simulated", () => {
  assert.match(app, /id: "acme-notes"/);
  assert.match(app, /installed_custom: true, source: "global \(opencode\)"/);
  assert.match(app, /not a catalog entry/);
  assert.match(app, /scene === "mcp-installed"/);
  assert.match(app, /no MCP server was contacted/);
  assert.match(checks, /mcp installed source stated/);
  assert.match(checks, /mcp installed problem stated/);
});

test("core contract: redacted summary, refusal matrix", () => {
  assert.match(mcp, /pub struct DesktopInstalledMcp/);
  assert.match(mcp, /pub fn desktop_installed_cards/);
  assert.match(mcp, /pub fn validate_desktop_installed_connect/);
  assert.match(mcp, /desktop_installed_summary_never_carries_secrets/);
  assert.match(mcp, /desktop_installed_cards_are_non_catalog_in_id_order/);
  assert.match(mcp, /desktop_installed_connect_refusals_name_the_fix/);
  assert.match(mcp, /boc mcp enable/);
});

test("shell contract: cards listed, connect/disconnect by installed id", () => {
  assert.match(shell, /installed_custom: bool/);
  assert.match(shell, /desktop_installed_cards\(&installed\)/);
  assert.match(shell, /async fn connect_installed_mcp_desktop\(/);
  assert.match(shell, /validate_desktop_installed_connect/);
  assert.match(shell, /spawn_with_env\(&command, &server\.args/);
  assert.match(shell, /server\.extra_headers\(\)/);
  /* Unknown = neither catalog nor installed. */
  assert.match(shell, /Unknown MCP server: \{id\}/);
  /* Round 255 superseded the stored-token-only
   * limit: custom OAuth signs in from its card. */
  assert.doesNotMatch(shell, /browser sign-in is catalog-entry based/);
});

test("UI contract: disabled/problem states offer no Connect", () => {
  assert.match(app, /st\.kind === "disabled"/);
  assert.match(app, /standing do-not-connect switch/);
  assert.match(app, /st\.kind === "problem"/);
  assert.match(app, /installed \\u00b7 /);
});

test("round 255: custom OAuth sign-in from the installed card", () => {
  /* Core decision + registration identifiers. */
  assert.match(mcp, /pub fn desktop_oauth_resource/);
  assert.match(mcp, /pub fn effective_oauth_registration/);
  assert.match(mcp, /desktop_oauth_resource_decision_matrix/);
  assert.match(mcp, /installed_oauth_registration_identifiers_only/);
  assert.match(mcp, /has_bearer: server\.bearer_token\(\)\.is_some\(\)/);
  /* One shared shell flow for catalog + installed,
   * pending status, sign-out on disconnect. */
  assert.match(shell, /enum McpOAuthTarget/);
  assert.match(shell, /McpOAuthTarget::Installed/);
  assert.match(shell, /desktop_oauth_resource\(saved\.as_ref\(\)\)/);
  assert.match(shell, /"pending_oauth"/);
  assert.match(shell, /signed out \(tokens deleted from the keyring\)/);
  /* DEMO card + copy, labelled simulated. */
  assert.match(app, /id: "acme-docs"/);
  assert.match(app, /installed_not_signed_in/);
  assert.match(app, /Sign in &amp; connect/);
  assert.match(app, /browser OAuth sign-in/);
  assert.match(checks, /mcp installed oauth sign-in offered/);
});
