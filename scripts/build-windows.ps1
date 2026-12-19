<#
.SYNOPSIS
  Build Better OpenCode (name undecided) on Windows: core tests, then
  the Tauri desktop bundle (NSIS + MSI by default).

.DESCRIPTION
  Prepared locally, NOT published: this script builds on your machine
  only. It never uploads, releases or signs anything. The installers
  it produces are UNSIGNED, so Windows SmartScreen will warn on first
  run — that is expected until a code-signing certificate exists
  (see docs/RELEASING.md, which lists every parked approval).

  Prerequisites (checked below, with install hints when missing):
    - Rust stable (rustup, MSVC toolchain) — https://rustup.rs
    - Microsoft C++ Build Tools (MSVC linker + Windows SDK)
    - WebView2 runtime (preinstalled on Windows 11; Evergreen
      installer otherwise)
    - Tauri CLI v2 (this script can install it with -InstallTauriCli)

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts\build-windows.ps1
  powershell -ExecutionPolicy Bypass -File scripts\build-windows.ps1 -Dev
  powershell -ExecutionPolicy Bypass -File scripts\build-windows.ps1 -Bundles nsis -SkipTests
#>
[CmdletBinding()]
param(
    # Run the app in dev mode instead of building installers.
    [switch]$Dev,
    # Skip the headless core/CLI test suite.
    [switch]$SkipTests,
    # Install tauri-cli 2.13.1 (pinned, = locked tauri) via cargo if missing (slow, one-time).
    [switch]$InstallTauriCli,
    # Bundle targets for `cargo tauri build` (comma-separated).
    [string]$Bundles = "nsis,msi"
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $RepoRoot

function Fail($Message) {
    Write-Host ""
    Write-Host "ERROR: $Message" -ForegroundColor Red
    exit 1
}
function Step($Message) {
    Write-Host ""
    Write-Host "==> $Message" -ForegroundColor Cyan
}

# ---------------------------------------------------------------- checks
Step "Checking prerequisites"
foreach ($tool in @("cargo", "rustc")) {
    if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) {
        Fail "$tool not found. Install Rust (MSVC toolchain) from https://rustup.rs, then reopen this shell."
    }
}
$rustcVersion = (& rustc --version)
Write-Host "  $rustcVersion"
if ($rustcVersion -notmatch "msvc") {
    Write-Host "  WARNING: rustc does not report an MSVC host. Tauri on Windows needs the" -ForegroundColor Yellow
    Write-Host "  x86_64-pc-windows-msvc toolchain:  rustup default stable-x86_64-pc-windows-msvc" -ForegroundColor Yellow
}
# MSVC linker: link.exe on PATH, or a Visual Studio install vswhere can see.
$hasLinker = [bool](Get-Command "link.exe" -ErrorAction SilentlyContinue)
if (-not $hasLinker) {
    $vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
    if (Test-Path $vswhere) {
        $vsPath = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
        $hasLinker = [bool]$vsPath
    }
}
if (-not $hasLinker) {
    Fail "Microsoft C++ Build Tools not found (no link.exe / VC tools). Install 'Desktop development with C++' from https://visualstudio.microsoft.com/visual-cpp-build-tools/, then retry."
}
Write-Host "  MSVC C++ tools: found"
# WebView2: registry key the Evergreen runtime registers.
$webview2 = Get-ItemProperty -Path "HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}" -ErrorAction SilentlyContinue
if ($webview2) {
    Write-Host "  WebView2 runtime: $($webview2.pv)"
} else {
    Write-Host "  WARNING: WebView2 runtime not detected. The built app needs it at runtime" -ForegroundColor Yellow
    Write-Host "  (preinstalled on Windows 11; otherwise: https://developer.microsoft.com/microsoft-edge/webview2/)." -ForegroundColor Yellow
}

$tauriCli = & cargo tauri --version 2>$null
if ($LASTEXITCODE -ne 0 -or -not $tauriCli) {
    if ($InstallTauriCli) {
        Step "Installing tauri-cli v2 (one-time, compiles from source)"
        cargo install tauri-cli --version "=2.13.1" --locked
        if ($LASTEXITCODE -ne 0) { Fail "cargo install tauri-cli failed." }
    } else {
        Fail "tauri-cli not found. Re-run with -InstallTauriCli, or: cargo install tauri-cli --version ""=2.13.1"" --locked"
    }
} else {
    Write-Host "  $tauriCli"
    if ($tauriCli -notmatch "2\.13\.1") {
        Write-Host "  WARNING: CI pins tauri-cli 2.13.1 (matching the locked tauri crate); local bundle may differ." -ForegroundColor Yellow
    }
}

# ----------------------------------------------------------------- tests
if (-not $SkipTests) {
    Step "Running headless tests (crates/core + crates/cli)"
    cargo test --workspace
    if ($LASTEXITCODE -ne 0) { Fail "cargo test failed — fix the core before bundling." }
} else {
    Write-Host "  Skipping tests (-SkipTests)."
}

# ----------------------------------------------------------------- build
if ($Dev) {
    Step "Starting dev app (cargo tauri dev) — Ctrl+C to stop"
    cargo tauri dev
    exit $LASTEXITCODE
}

Step "Building desktop bundle ($Bundles) — unsigned, local only"
cargo tauri build --bundles $Bundles
if ($LASTEXITCODE -ne 0) { Fail "cargo tauri build failed." }

$bundleDir = Join-Path $RepoRoot "src-tauri\target\release\bundle"
Step "Done. Installers (unsigned — SmartScreen will warn):"
if (Test-Path $bundleDir) {
    Get-ChildItem -Path $bundleDir -Recurse -Include *.exe, *.msi |
        ForEach-Object { Write-Host "  $($_.FullName)" }
} else {
    Write-Host "  (bundle directory not found at $bundleDir — check the build output above)"
}
Write-Host ""
Write-Host "Nothing was uploaded or published. Signing, the final app name/identifier"
Write-Host "and any release channel are parked approvals — see docs/RELEASING.md."
