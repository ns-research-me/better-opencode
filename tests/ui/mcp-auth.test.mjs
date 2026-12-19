/* Round 358 MCP auth list/logout (OpenCode parity
 * row 44): `boc mcp auth list|ls` lists OAuth-capable
 * installed servers and sign-in presence (keyring
 * values never shown, unreadable keyring is unknown
 * not absent, --all names non-OAuth servers) and
 * `boc mcp logout <id>` previews by default, --yes
 * deleting only the OS-keyring sign-in while naming
 * an Authorization header that still authenticates.
 * Terminal sign-in refuses honestly (desktop browser
 * flow). Core/CLI behaviour is Rust-tested; here the
 * CLI/help/completions contract is pinned. No
 * desktop/DEMO surface: terminal command.
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const cli = read("crates/cli/src/main.rs");
const core = read("crates/core/src/mcp.rs");
const completions = read("crates/core/src/completions.rs");

test("core: oauth-capable classification, unknown, header presence", () => {
  for (const needle of [
    "pub fn mcp_auth_statuses",
    "pub enum McpSignIn",
    "McpSignIn::Unknown",
    "pub fn oauth_capable",
    "pub fn has_header_credential",
    "mcp_auth_statuses_classify_presence_only",
  ]) {
    assert.ok(core.includes(needle), needle);
  }
});

test("CLI: auth list/logout shapes, sign-in refused, preview first", () => {
  for (const needle of [
    "McpArgs::AuthList",
    "McpArgs::Logout",
    "boc mcp auth list|ls [--all] [--json]",
    "boc mcp logout [--json] [--dry-run] [--yes] <id>",
    "signing in to an MCP server from this terminal is not built",
    "unknown, not absent",
    "authenticates without the sign-in",
    "case-sensitive, so nothing was",
    "mcp_auth_list_and_logout_args_and_render",
  ]) {
    assert.ok(cli.includes(needle), needle);
  }
});

test("completions spec carries mcp ls/auth/logout", () => {
  assert.ok(completions.includes('"List the MCP catalog"'));
  assert.ok(completions.includes(
    '"List OAuth-capable servers and sign-in status (auth list|ls)"'));
  assert.ok(completions.includes(
    '"Clear a stored MCP sign-in from the OS keyring (preview first)"'));
});
