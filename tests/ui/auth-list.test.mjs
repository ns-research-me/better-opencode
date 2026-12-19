/* Round 356 auth list/logout (OpenCode parity
 * row 39): `boc auth list|ls` lists authenticated
 * providers by key source (env, OS keyring, literal
 * config key — presence/source only, values never
 * shown, unreadable keyring is unknown not absent)
 * and `boc auth logout` previews by default, --yes
 * deleting only the keyring entry. `auth login`
 * refuses honestly. Core/CLI behaviour is
 * Rust-tested; here the CLI/help/completions
 * contract is pinned. No desktop/DEMO surface:
 * this is a terminal command, nothing is staged.
 * Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const cli = read("crates/cli/src/main.rs");
const core = read("crates/core/src/auth.rs");
const keyring = read("crates/core/src/keyring_store.rs");
const completions = read("crates/core/src/completions.rs");

test("core: source order, unknown keyring, presence only", () => {
  for (const needle of [
    "pub enum AuthKeySource",
    "KeyringPresence::Unknown",
    "resolution_order_env_then_keyring_then_config",
    "unreadable_keyring_is_unknown_never_absent",
    "experiential_chain_is_the_exact_preset_variable",
    "EXPERIENTIAL_LABS_API_KEY",
  ]) {
    assert.ok(core.includes(needle), needle);
  }
  assert.ok(keyring.includes("pub fn has_provider_api_key"));
  assert.ok(keyring.includes("pub fn logout_provider_api_key"));
  assert.ok(keyring.includes("provider_key_presence_and_logout"));
});

test("CLI: strict auth shapes, login refused, values never echoed", () => {
  for (const needle of [
    "fn parse_auth_args",
    "fn auth_command",
    "fn render_auth_list",
    "boc auth [list|ls] [--all] [--json|--format json|default]",
    "boc auth logout <provider-id> [--yes|--dry-run] [--json]",
    "boc auth login is not built",
    "unknown, not absent",
    "auth_args_list_ls_logout_and_refusals_without_echo",
    "auth_list_render_and_json_are_presence_only",
  ]) {
    assert.ok(cli.includes(needle), needle);
  }
});

test("completions spec carries auth list/ls/logout", () => {
  assert.ok(completions.includes('"auth"'));
  assert.ok(completions.includes(
    '"List authenticated providers by key source"'));
  assert.ok(completions.includes(
    '"Delete a provider key from the OS keyring (preview first)"'));
});
