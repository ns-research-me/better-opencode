/* Round 120 SignPath preparation: the approved signing
 * route is free code signing via the SignPath Foundation
 * after the first release, with Microsoft Store MSIX as a
 * second channel — prepared now, applied for never (yet).
 * These tests pin the policy page's honest status, the
 * consistent signed-binary metadata, and the parked
 * release workflow (builds from source, hashes artifacts,
 * signing step a no-op placeholder). Nothing here signs,
 * publishes or enables anything. Run:
 * node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const policy = read("docs/CODE-SIGNING.md");
const releasing = read("docs/RELEASING.md");
const readme = read("README.md");
const workflow = read(".github/workflows/release.yml");
const tauri = JSON.parse(read("src-tauri/tauri.conf.json"));

test("policy states the plan honestly: prepared, not applied", () => {
  assert.match(policy, /prepared, not applied for, nothing signed yet/);
  assert.match(policy, /No signed binaries exist/);
  assert.match(policy,
    /Free code signing provided by SignPath\.io, certificate by\s+>?\s*SignPath Foundation\./);
  assert.match(policy, /describes the plan, not a current/);
  assert.match(policy, /Microsoft Store \(MSIX\)/);
  assert.match(policy, /prepared but not submitted/);
});

test("roles are honest for a sole maintainer; MFA is his action", () => {
  assert.match(policy, /\*\*Author\*\* — Nibal Sleem/);
  assert.match(policy, /\*\*Reviewer\*\* — also Nibal Sleem today/);
  assert.match(policy, /\*\*Approver\*\* — Nibal Sleem/);
  assert.match(policy, /not a legally\s+registered company/);
  assert.match(policy, /multi-factor\s+authentication \(MFA\)/);
  assert.match(policy, /GitHub account/);
  assert.match(policy, /SignPath account/);
});

test("privacy position matches the code: no telemetry, keyring keys", () => {
  assert.match(policy, /No telemetry, no analytics, no crash reporting/);
  assert.match(policy, /OS keyring/);
  assert.match(policy, /never bundled with the app/);
  assert.match(policy, /Local-first storage/);
  assert.match(policy, /no endpoint configured by default/);
});

test("binary metadata is consistent across Tauri and Cargo", () => {
  assert.equal(tauri.productName, "Better OpenCode");
  assert.equal(tauri.app.windows[0].title, "Better OpenCode");
  assert.equal(tauri.bundle.publisher, "Nibal Sleem");
  assert.match(tauri.bundle.copyright, /Nibal Sleem/);
  const version = tauri.version;
  assert.match(read("src-tauri/Cargo.toml"),
    new RegExp('^version = "' + version.replace(/\./g, "\\.") + '"', "m"));
  assert.match(read("Cargo.toml"),
    new RegExp('^version = "' + version.replace(/\./g, "\\.") + '"', "m"));
  assert.match(read("src-tauri/Cargo.toml"), /authors = \["Nibal Sleem"\]/);
  assert.match(read("Cargo.toml"), /authors = \["Nibal Sleem"\]/);
  /* Working title + placeholder identifier stay parked. */
  assert.match(policy, /working title/);
  assert.match(policy, /app\.betteropencode\.desktop/);
});

test("release workflow is manual, verifiable, signing is a no-op", () => {
  assert.match(workflow, /v0\.1\.0 was\n# published 2026-12-19/);
  assert.doesNotMatch(workflow, /PARKED/);
  assert.match(workflow, /workflow_dispatch:/);
  assert.doesNotMatch(workflow, /^\s+push:/m);
  assert.match(workflow, /permissions:\n\s+contents: read/);
  assert.match(workflow, /cargo test --workspace/);
  assert.match(workflow, /SHA256SUMS\.txt/);
  assert.match(workflow, /Get-FileHash/);
  /* The signing step exists but cannot run as committed. */
  assert.match(workflow, /Sign with SignPath \(placeholder — not configured\)/);
  assert.match(workflow, /if: false/);
  assert.doesNotMatch(workflow, /secrets\./);
});

test("README and RELEASING link the policy and the plan", () => {
  assert.match(readme, /docs\/CODE-SIGNING\.md/);
  assert.match(releasing, /CODE-SIGNING\.md/);
  assert.match(releasing, /SignPath Foundation/);
  assert.match(releasing, /Microsoft Store \(MSIX\)/);
  assert.match(releasing, /release\.yml/);
});
