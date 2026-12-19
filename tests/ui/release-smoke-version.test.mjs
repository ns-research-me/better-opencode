/* Round 422: Windows smoke script, version-bump readiness,
 * hero screenshots. No pwsh on the dev VM, so the PowerShell
 * is content-asserted here (ASCII-only for Windows
 * PowerShell 5.1, balanced braces outside strings, every
 * promised check present, no network/key/publish verbs);
 * its first real run is Windows CI. The bump script is
 * asserted dry-run-by-default with every authoritative file
 * named; it was dry-run here and --apply-proven on a scratch
 * copy, never on this tree (version stays 0.1.0 pending the
 * owner). Run: node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync, statSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const smoke = read("scripts/smoke-windows.ps1");
const bump = read("scripts/bump-version.py");
const readme = read("README.md");
const notes = read("docs/RELEASE-NOTES-DRAFT.md");
const releasing = read("docs/RELEASING.md");

test("smoke script is PS5.1-safe ASCII with balanced braces", () => {
  assert.ok([...smoke].every((c) => c.charCodeAt(0) < 128),
    "non-ASCII breaks Windows PowerShell 5.1 without a BOM");
  const stripped = smoke
    .replace(/<#[\s\S]*?#>/, "")
    .replace(/"(?:`.|[^"])*"|'(?:''|[^'])*'/g, '""')
    .replace(/#.*$/gm, "");
  for (const [open, close] of [["{", "}"], ["(", ")"], ["[", "]"]]) {
    assert.equal(stripped.split(open).length,
      stripped.split(close).length, `${open}${close} balance`);
  }
  assert.match(smoke, /\[CmdletBinding\(\)\]/);
  assert.match(smoke, /\$ErrorActionPreference = "Stop"/);
});

test("smoke script covers artifacts, hashes, boc, install, MSI", () => {
  for (const needle of [
    String.raw`_x64-setup\.exe`, String.raw`_x64_en-US\.msi`,
    String.raw`_x64-portable\.exe`, String.raw`^boc_(?<v>`,
    String.raw`^SHA256SUMS\.txt$`, "Get-FileHash",
    "0x8664", "0x014c", // app/CLI x64, NSIS x86 bootstrapper or x64
    '"--version"', '"-V"', '"--help"', "Quick start",
    "smoke-test-no-such-command", "completions powershell",
    "Register-ArgumentCompleter", "doctor --json",
    "FileVersionInfo", // portable version resource
    "/S /D=", "uninstall", // NSIS silent install/uninstall
    "F3017226-FE2A-4295-8BDF-00C3A9A7E4C5", // WebView2 check
    "AllowWebView2Download", "SkipInstall",
    String.raw`WindowsInstaller.Installer`, "ProductVersion",
    "msiexec /i", "SUMMARY:", "exit 1",
  ]) {
    assert.ok(smoke.includes(needle), needle);
  }
  /* Temp profile isolation, restored afterwards. */
  assert.match(smoke, /boc-smoke-/);
  assert.match(smoke, /\$env:APPDATA = /);
  assert.match(smoke, /SetEnvironmentVariable\(\$name, \$savedEnv/);
});

test("smoke script never networks, keys, publishes or signs", () => {
  assert.doesNotMatch(smoke,
    /Invoke-WebRequest|Invoke-RestMethod|Start-BitsTransfer|curl|wget/i);
  assert.doesNotMatch(smoke, /gh release|signtool|Read-Host.*key/i);
  assert.match(smoke, /no network, no keys, nothing published/);
});

test("bump script is dry-run by default, complete, honest", () => {
  assert.match(bump, /DRY RUN BY DEFAULT/);
  assert.match(bump, /"--apply", action="store_true"/);
  assert.match(bump, /if args\.apply and new_text != text/);
  for (const file of [
    "Cargo.toml", "src-tauri/Cargo.toml", "src-tauri/tauri.conf.json",
    "README.md", "docs/RELEASE-NOTES-DRAFT.md", "docs/CODE-SIGNING.md",
    "ui/app.js", "tests/ui/windows-ci-build.test.mjs",
    "tests/ui/update-status.test.mjs", "tests/ui/update-slash.test.mjs",
  ]) {
    assert.ok(bump.includes(`"${file}"`), file);
  }
  /* Leftovers are listed, lockfiles regenerated not edited. */
  assert.match(bump, /left alone on purpose/);
  assert.match(bump, /cargo check --workspace/);
  assert.doesNotMatch(bump, /subprocess|os\.system|urllib/);
});

test("hero screenshots exist and are referenced honestly", () => {
  for (const name of ["chat", "mcp", "serve"]) {
    const path = join(root, "docs", "screenshots", `${name}.png`);
    assert.ok(existsSync(path) && statSync(path).size > 0, name);
  }
  /* README top (before Install), DEMO labelled, serve fixture. */
  const top = readme.slice(0, readme.indexOf("## Install (Windows)"));
  assert.match(top, /\(docs\/screenshots\/chat\.png\)/);
  assert.match(top, /\(docs\/screenshots\/mcp\.png\)/);
  assert.match(top, /\(docs\/screenshots\/serve\.png\)/);
  assert.match(top, /DEMO mode, mock data/);
  assert.match(top, /fixture session/);
  /* Release draft: repo-relative paths + raw-URL swap note. */
  assert.match(notes, /\(screenshots\/chat\.png\)/);
  assert.match(notes, /\(screenshots\/mcp\.png\)/);
  assert.match(notes, /\(screenshots\/serve\.png\)/);
  assert.match(notes, /raw\.githubusercontent\.com/);
  assert.match(notes, /DEMO \(mock data\)/);
});

test("RELEASING documents smoke + bump, version untouched", () => {
  assert.match(releasing, /scripts\\smoke-windows\.ps1/);
  assert.match(releasing, /bump-version\.py --to 1\.0\.0/);
  assert.match(releasing, /real tree stays `0\.1\.0`/);
  const tauri = JSON.parse(read("src-tauri/tauri.conf.json"));
  assert.equal(tauri.version, "0.1.0");
  assert.equal(tauri.productName, "Better OpenCode");
  assert.equal(tauri.identifier, "app.betteropencode.desktop");
});
