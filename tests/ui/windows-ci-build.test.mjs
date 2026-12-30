/* Round 296 CI Windows build preparation: the
 * near-black redesign was approved 2026-12-18
 * and the Windows proof route is CI only (not
 * the owner's PC). The manual workflow must test
 * first, build the Tauri shell into unsigned
 * NSIS/MSI + exe, hash them, and publish/sign
 * nothing by itself. The repo is public and
 * v0.1.0 was published 2026-12-19. Run:
 * node --test "tests/ui/*.test.mjs" */
import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync, statSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const workflow = read(".github/workflows/windows-build.yml");
const ci = read(".github/workflows/ci.yml");
const release = read(".github/workflows/release.yml");
const tauri = JSON.parse(read("src-tauri/tauri.conf.json"));

test("windows workflow is manual-only, read-only, secret-free", () => {
  assert.match(workflow, /v0\.1\.0 was\n# published 2026-12-19/);
  assert.doesNotMatch(workflow, /PARKED/);
  assert.match(workflow, /redesign was APPROVED/);
  assert.match(workflow, /will not run it on his PC/);
  assert.match(workflow, /on:\n\s+workflow_dispatch:/);
  assert.doesNotMatch(workflow, /^\s+(push|pull_request):/m);
  assert.match(workflow, /permissions:\n\s+contents: read/);
  assert.doesNotMatch(workflow, /secrets\./);
  assert.doesNotMatch(workflow, /contents: write|packages: write/);
  assert.match(workflow, /runs-on: windows-latest/);
  assert.match(workflow, /x86_64-pc-windows-msvc/);
  assert.match(workflow,
    /GIT_CONFIG_KEY_0: core\.autocrlf\n\s+GIT_CONFIG_VALUE_0: "false"/);
});

test("tests run before bundling; bundle targets are allowlisted", () => {
  const testAt = workflow.indexOf("cargo test --workspace");
  const uiAt = workflow.indexOf('node --test "tests/ui/*.test.mjs"');
  const buildAt = workflow.indexOf("cargo tauri build");
  assert.ok(testAt > -1 && uiAt > testAt && buildAt > uiAt);
  assert.match(workflow, /cargo clippy --workspace --all-targets -- -D warnings/);
  assert.match(workflow, /rustfmt --edition 2021 --check src-tauri\/src\/main\.rs/);
  assert.match(workflow, /cargo install tauri-cli --version "=2\.13\.1" --locked/);
  assert.match(workflow, /unsupported bundle target/);
  assert.match(workflow, /default: "nsis,msi"/);
});

test("artifacts are hashed and uploaded, never released", () => {
  assert.match(workflow, /SHA256SUMS\.txt/);
  assert.match(workflow, /Get-FileHash/);
  assert.match(workflow, /dist\/\*\.exe/);
  assert.match(workflow, /dist\/\*\.msi/);
  assert.match(workflow, /release\/better-opencode\.exe/);
  assert.match(workflow, /if-no-files-found: error/);
  assert.doesNotMatch(workflow, /gh release|action-gh-release/);
  /* Round 419: portable exe is required, not optional, and a
   * requested bundle that did not appear fails the run. */
  assert.match(workflow, /"portable exe"/);
  assert.match(workflow, /"MSI"/);
  assert.match(workflow, /"NSIS setup"/);
  /* Release workflow: same gates, validated bundles (no raw
   * input interpolation into pwsh), portable exe hashed+uploaded. */
  assert.match(release, /cargo clippy --workspace --all-targets -- -D warnings/);
  assert.match(release, /unsupported bundle target/);
  assert.doesNotMatch(release, /cargo tauri build --bundles "\$\{\{/);
  assert.match(release, /"portable exe"/);
  assert.match(release, /release\/better-opencode\.exe/);
  /* Round 421: exact staged release set in both workflows —
   * versioned space-free names derived from tauri.conf.json,
   * portable distinct from setup, boc CLI built + required,
   * workspace/tauri version drift refused. */
  for (const wf of [workflow, release]) {
    assert.match(wf, /cargo build --release -p boc-cli --bin boc/);
    assert.match(wf, /\$\{slug\}_\$\{ver\}_x64-setup\.exe/);
    assert.match(wf, /\$\{slug\}_\$\{ver\}_x64_en-US\.msi/);
    assert.match(wf, /\$\{slug\}_\$\{ver\}_x64-portable\.exe/);
    assert.match(wf, /boc_\$\{ver\}_x64\.exe/);
    assert.match(wf, /boc CLI exe/);
    assert.match(wf, /version drift/);
    assert.match(wf, /dist\/SHA256SUMS\.txt/);
    assert.doesNotMatch(wf, /bundle\/SHA256SUMS/);
  }
  assert.match(release, /timeout-minutes: 90/);
  /* Signing stays the parked no-op in release.yml. */
  assert.match(release, /Sign with SignPath \(placeholder — not configured\)/);
  assert.match(release, /if: false/);
  assert.doesNotMatch(release, /secrets\./);
});

test("ci workflow keeps existing triggers, read-only", () => {
  assert.match(ci, /v0\.1\.0 released on\n# 2026-12-19/);
  assert.doesNotMatch(ci, /PARKED/);
  assert.match(ci, /permissions:\n\s+contents: read/);
  assert.doesNotMatch(ci, /secrets\./);
});

test("tauri config: working title, placeholder id, icons, CSP", () => {
  assert.equal(tauri.productName, "Better OpenCode");
  assert.equal(tauri.version, "0.1.0");
  assert.equal(tauri.identifier, "app.betteropencode.desktop");
  assert.equal(tauri.build.frontendDist, "../ui");
  assert.ok(existsSync(join(root, "ui", "index.html")));
  assert.match(tauri.app.security.csp, /default-src 'self'/);
  assert.doesNotMatch(tauri.app.security.csp, /https?:\/\/(?!ipc\.localhost)/);
  /* Round 419 explicit Windows bundle behaviour: per-user NSIS
   * (no admin prompt), WebView2 bootstrapper downloaded silently
   * only if missing, English MSI. */
  assert.equal(tauri.bundle.windows.nsis.installMode, "currentUser");
  assert.equal(tauri.bundle.windows.nsis.displayLanguageSelector, false);
  assert.equal(tauri.bundle.windows.webviewInstallMode.type,
    "downloadBootstrapper");
  assert.equal(tauri.bundle.windows.wix.language, "en-US");
  assert.doesNotMatch(tauri.bundle.longDescription, /name undecided/);
  assert.match(tauri.bundle.longDescription, /Experiential Labs/);
  for (const icon of tauri.bundle.icon) {
    const path = join(root, "src-tauri", icon);
    assert.ok(existsSync(path) && statSync(path).size > 0, icon);
  }
  /* PNG icon dimensions match their filenames. */
  for (const [file, size] of [["32x32.png", 32], ["128x128.png", 128],
      ["128x128@2x.png", 256]]) {
    const data = readFileSync(join(root, "src-tauri", "icons", file));
    assert.equal(data.readUInt32BE(16), size, file);
    assert.equal(data.readUInt32BE(20), size, file);
  }
});

test("round 423 workflow audit: credentials, caches, staging, smoke", () => {
  for (const wf of [workflow, release, ci]) {
    assert.match(wf, /persist-credentials: false/);
    assert.match(wf, /cache-on-failure: true/);
    assert.match(wf, /permissions:\n\s+contents: read/);
    assert.doesNotMatch(wf, /contents: write|secrets\./);
  }
  /* Round 427 compile-fix loop: every workflow uploads a
     failure-diagnostics bundle (versions/config/listings, no
     secrets) so the first red Windows run is diagnosable from
     the run page; it never publishes or releases anything. */
  for (const wf of [workflow, release, ci]) {
    assert.match(wf, /Collect failure diagnostics \(no secrets/);
    assert.match(wf, /Upload failure diagnostics \(not a release\)/);
    assert.match(wf, /if: failure\(\)/);
    assert.match(wf, /ci-diagnostics\/\*\*/);
    assert.match(wf, /if-no-files-found: ignore/);
  }
  assert.match(workflow,
    /better-opencode-windows-failure-diagnostics/);
  assert.match(release,
    /better-opencode-release-failure-diagnostics/);
  assert.match(ci, /ci-failure-diagnostics-\$\{\{ matrix\.os \}\}/);
  /* Installer is English-only by design (app chrome EN/AR);
     README + release notes must say so where downloads are. */
  assert.match(read("README.md"), /installers themselves are \*\*English-only\*\*/);
  assert.match(read("docs/RELEASE-NOTES-DRAFT.md"),
    /installers are\n\s+English-only/);
  assert.match(read("docs/RELEASING.md"), /triage playbook/);
  assert.match(ci, /timeout-minutes: 60/);
  assert.match(ci, /timeout-minutes: 30/);
  for (const wf of [workflow, release]) {
    assert.match(wf, /shared-key: windows/);
    assert.match(wf, /actions\/cache@0057852bfaa89a56745cba8c7296529d2fc39830/);
    assert.match(wf, /cargo-tauri\.exe/);
    assert.match(wf, /cache-hit != 'true'/);
    assert.match(wf, /cargo tauri --version/);
    /* Staging parses the allowlist, never substring-matches,
       starts from an empty dist/, and counts the set. */
    assert.doesNotMatch(wf, /BUNDLES -match/);
    assert.match(wf, /\$targets -contains "nsis"/);
    assert.match(wf, /Remove-Item dist -Recurse -Force/);
    assert.match(wf, /staged \$\(\$files\.Count\) files/);
    assert.match(wf, /-LiteralPath/);
    /* Smoke runs on the runner for the full set, before
       upload; upload still happens after a smoke failure. */
    const smokeAt = wf.indexOf("smoke-windows.ps1");
    const uploadAt = wf.indexOf(
      "actions/upload-artifact@ea165f8d65b6e75b540449e92b4886f43607fa02");
    assert.ok(smokeAt > -1 && uploadAt > smokeAt);
    assert.match(wf, /contains\(inputs\.bundles, 'nsis'\)/);
    assert.match(wf, /hashFiles\('dist\/SHA256SUMS\.txt'\)/);
    assert.match(wf, /compression-level: 0/);
    assert.match(wf, /timeout-minutes: 90/);
    assert.match(wf, /cancel-in-progress: false/);
  }
});

test("round 424 first-compile preemption: CLI pin, ACL, bundle surface", () => {
  /* tauri-cli pinned exactly to the locked tauri crate in both
     workflows + local script; cache key carries the version so
     a stale binary can never satisfy the pin silently. */
  const lock = read("src-tauri/Cargo.lock");
  assert.match(lock, /name = "tauri"\nversion = "2\.13\.1"/);
  for (const wf of [workflow, release]) {
    assert.match(wf, /cargo install tauri-cli --version "=2\.13\.1" --locked/);
    assert.match(wf, /key: tauri-cli-2\.13\.1-/);
    assert.match(wf, /tauri-cli is not 2\.13\.1/);
    assert.doesNotMatch(wf, /tauri-cli --version "\^2"/);
  }
  const ps1 = read("scripts/build-windows.ps1");
  assert.match(ps1, /cargo install tauri-cli --version "=2\.13\.1" --locked/);
  /* Window label explicit: capability + shell both target
     "main"; relying on the implicit default is a rename trap. */
  assert.equal(tauri.app.windows[0].label, "main");
  const cap = JSON.parse(read("src-tauri/capabilities/default.json"));
  assert.deepEqual(cap.windows, ["main"]);
  assert.deepEqual(cap.permissions,
    ["core:event:allow-listen", "core:event:allow-unlisten"]);
  /* Plugins initialised in Rust match the capability surface:
     dialog + notification are Rust-only (F-04 least privilege). */
  const shell = read("src-tauri/src/main.rs");
  assert.match(shell, /\.plugin\(tauri_plugin_dialog::init\(\)\)/);
  assert.match(shell, /\.plugin\(tauri_plugin_notification::init\(\)\)/);
  assert.match(shell, /\.run\(tauri::generate_context!\(\)\)/);
  assert.ok(!cap.permissions.some((x) => x.startsWith("notification:")));
  /* No sidecar/resources/build step: frontendDist is the raw
     ui/ tree, boc ships as its own download, nothing external
     is fetched at bundle time beyond NSIS/WebView2 tooling. */
  assert.equal(tauri.bundle.resources, undefined);
  assert.equal(tauri.bundle.externalBin, undefined);
  assert.equal(tauri.build.beforeBuildCommand, undefined);
  assert.equal(tauri.build.beforeDevCommand, undefined);
  assert.equal(tauri.bundle.windows.webviewInstallMode.silent, true);
  assert.deepEqual(tauri.bundle.windows.nsis.languages, ["English"]);
  assert.equal(tauri.bundle.windows.nsis.installerIcon, "icons/icon.ico");
  /* Round 426 installer UX: uninstaller uses the same icon (not
   * the NSIS default), welcome/finish sidebar + inner-page header
   * are branded near-black BMPs at the NSIS-recommended sizes,
   * and the MSI upgrade code is pinned explicitly. The pinned
   * GUID equals Tauri's current default derivation
   * (UUIDv5/DNS of "Better OpenCode.exe.app.x64"), so pinning
   * changes nothing today but a future product rename can no
   * longer silently change the MSI upgrade identity — this
   * value must never change once an MSI ships. */
  assert.equal(tauri.bundle.windows.nsis.uninstallerIcon, "icons/icon.ico");
  assert.equal(tauri.bundle.windows.wix.upgradeCode,
    "566c9590-f16e-5484-9aee-e0cfcadb3083");
  for (const [key, w, h] of [["sidebarImage", 164, 314],
      ["headerImage", 150, 57]]) {
    const rel = tauri.bundle.windows.nsis[key];
    const bmp = readFileSync(join(root, "src-tauri", rel));
    assert.equal(bmp.subarray(0, 2).toString(), "BM", rel);
    assert.equal(bmp.readInt32LE(18), w, rel);
    assert.equal(Math.abs(bmp.readInt32LE(22)), h, rel);
  }
  /* Icon embedding paths: real ICO/ICNS containers, not PNGs
     with renamed extensions (bundler rejects those late). */
  const ico = readFileSync(join(root, "src-tauri/icons/icon.ico"));
  assert.deepEqual([...ico.subarray(0, 4)], [0, 0, 1, 0]);
  const icns = readFileSync(join(root, "src-tauri/icons/icon.icns"));
  assert.equal(icns.subarray(0, 4).toString(), "icns");
  /* frontendDist contents: every src/href in index.html is a
     local file that exists — no CDN/external refs for the CSP
     (default-src 'self') to block on first launch. */
  const html = read("ui/index.html");
  for (const m of html.matchAll(/(?:src|href)="([^"]+)"/g)) {
    assert.doesNotMatch(m[1], /^(https?:)?\/\//, m[1]);
    if (!m[1].startsWith("#")) {
      assert.ok(existsSync(join(root, "ui", m[1])), m[1]);
    }
  }
});
