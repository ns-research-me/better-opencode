<#
.SYNOPSIS
  Smoke-test staged Windows release artifacts in dist/ (round 422).

.DESCRIPTION
  Run this on a Windows CI runner or a spare Windows box AFTER the
  "Windows build" / release workflow has staged dist/. It is NOT
  part of the build and publishes, signs, uploads and downloads
  nothing. No network, no API-key entry, no account sign-in.

  Checks, in order:
    1. dist/ holds exactly the five release files (NSIS setup,
       MSI, portable exe, boc CLI exe, SHA256SUMS.txt) with one
       consistent version in every filename.
    2. Every SHA256SUMS.txt line matches the file on disk, and
       the sums file lists exactly the four artifacts.
    3. The app and CLI are x64 PE binaries; the NSIS installer
       is a valid x86 or x64 PE bootstrapper.
    4. boc_*.exe: --version / -V print exactly "boc <version>",
       --help exits 0 and its first screen shows the quick
       start, an unknown command exits non-zero, PowerShell
       completions print a Register-ArgumentCompleter script,
       and `doctor --json` runs read-only against a throwaway
       temp profile (APPDATA/LOCALAPPDATA/USERPROFILE redirected,
       restored afterwards; key presence only, never values).
    5. Portable exe exists; its version resource, when readable,
       matches the filename version (blank resource = SKIP, not
       PASS - Tauri may not stamp one).
    6. NSIS: silent per-user install into a temp folder
       (/S /D=...), launch the installed exe against the temp
       profile, confirm the process stays up, kill it, silent
       uninstall, confirm the folder is gone. SKIPPED (not
       failed) when -SkipInstall is given, and skipped when the
       WebView2 runtime is missing, because the installer would
       otherwise download it - this script never uses the
       network. Pass -AllowWebView2Download only on a box where
       that download is acceptable.
    7. MSI: read-only inspection only (ProductName/ProductVersion
       via the Windows Installer COM API when available). It is
       never installed here: the MSI is the managed/group-policy
       route and may need admin. Guidance is printed instead.

  Exit code 0 only when nothing FAILed (SKIPs are reported but
  do not fail the run; read them - a skipped install is not a
  proven install). Builds are unsigned until code signing
  exists, so SmartScreen may warn on a desktop box; on CI this
  script runs the files directly and no prompt appears.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts\smoke-windows.ps1
  powershell -ExecutionPolicy Bypass -File scripts\smoke-windows.ps1 -DistDir dist -SkipInstall
#>
[CmdletBinding()]
param(
    # Folder holding the staged artifacts.
    [string]$DistDir = "dist",
    # Expected version; derived from the boc filename if omitted.
    [string]$ExpectedVersion = "",
    # Skip the NSIS install/launch/uninstall leg.
    [switch]$SkipInstall,
    # Allow the NSIS installer to download WebView2 if missing
    # (the only network use; off by default).
    [switch]$AllowWebView2Download,
    # Seconds to wait for install / launch / uninstall steps.
    [int]$TimeoutSeconds = 120
)

$ErrorActionPreference = "Stop"
$script:Pass = 0
$script:Fail = 0
$script:Skip = 0
$script:Results = @()

function Report($Status, $Name, $Detail) {
    $script:Results += ("{0}  {1}{2}" -f $Status, $Name,
        $(if ($Detail) { " - $Detail" } else { "" }))
    if ($Status -eq "PASS") { $script:Pass++ }
    elseif ($Status -eq "FAIL") { $script:Fail++ }
    else { $script:Skip++ }
    $color = "Yellow"
    if ($Status -eq "PASS") { $color = "Green" }
    if ($Status -eq "FAIL") { $color = "Red" }
    Write-Host $script:Results[-1] -ForegroundColor $color
}

# Run a native exe, capture stdout+stderr and the exit code
# without PowerShell treating stderr text as an error.
function Invoke-Exe($Path, $Arguments, $TimeoutSec) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $Path
    $psi.Arguments = $Arguments
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.CreateNoWindow = $true
    $proc = [System.Diagnostics.Process]::Start($psi)
    $stdout = $proc.StandardOutput.ReadToEndAsync()
    $stderr = $proc.StandardError.ReadToEndAsync()
    if (-not $proc.WaitForExit($TimeoutSec * 1000)) {
        try { $proc.Kill() } catch { }
        return @{ ExitCode = -1; Out = ""; Err = "timed out after ${TimeoutSec}s" }
    }
    $proc.WaitForExit()  # flush async readers
    return @{
        ExitCode = $proc.ExitCode
        Out = $stdout.Result
        Err = $stderr.Result
    }
}

# PE machine check: MZ header, PE signature, then machine type.
function Get-PeMachine($Path) {
    $bytes = [System.IO.File]::ReadAllBytes($Path)
    if ($bytes.Length -lt 0x40 -or $bytes[0] -ne 0x4D -or $bytes[1] -ne 0x5A) {
        return $null
    }
    $peAt = [System.BitConverter]::ToInt32($bytes, 0x3C)
    if ($peAt -lt 0 -or $peAt + 6 -gt $bytes.Length) { return $null }
    if ($bytes[$peAt] -ne 0x50 -or $bytes[$peAt + 1] -ne 0x45) { return $null }
    return [System.BitConverter]::ToUInt16($bytes, $peAt + 4)
}

Write-Host "== Better OpenCode Windows smoke test =="
Write-Host "DistDir: $DistDir (no network, no keys, nothing published)"

if (-not (Test-Path $DistDir -PathType Container)) {
    Report "FAIL" "dist folder" "$DistDir not found - stage artifacts first"
    Write-Host "`nSUMMARY: $($script:Pass) pass, $($script:Fail) fail, $($script:Skip) skip"
    exit 1
}
$dist = (Resolve-Path $DistDir).Path
$files = @(Get-ChildItem $dist -File)

# ---- 1. exact artifact set, one version --------------------
$patterns = [ordered]@{
    "NSIS setup"    = "^.+_(?<v>\d+\.\d+\.\d+)_x64-setup\.exe$"
    "MSI"           = "^.+_(?<v>\d+\.\d+\.\d+)_x64_en-US\.msi$"
    "portable exe"  = "^.+_(?<v>\d+\.\d+\.\d+)_x64-portable\.exe$"
    "boc CLI exe"   = "^boc_(?<v>\d+\.\d+\.\d+)_x64\.exe$"
    "SHA256SUMS"    = "^SHA256SUMS\.txt$"
}
$found = @{}
$versions = @()
foreach ($label in $patterns.Keys) {
    $hits = @($files | Where-Object { $_.Name -match $patterns[$label] })
    if ($hits.Count -ne 1) {
        Report "FAIL" "artifact: $label" "found $($hits.Count), expected exactly 1"
    } else {
        $found[$label] = $hits[0]
        Report "PASS" "artifact: $label" $hits[0].Name
        if ($hits[0].Name -match $patterns[$label] -and $Matches.v) {
            $versions += $Matches.v
        }
    }
}
$extra = @($files | Where-Object {
    $name = $_.Name
    -not ($patterns.Values | Where-Object { $name -match $_ })
})
if ($extra.Count -gt 0) {
    Report "FAIL" "no extra files in dist" ($extra.Name -join ", ")
}
$uniqueVersions = @($versions | Select-Object -Unique)
if ($uniqueVersions.Count -eq 1) {
    Report "PASS" "one version in all filenames" $uniqueVersions[0]
    if (-not $ExpectedVersion) { $ExpectedVersion = $uniqueVersions[0] }
} elseif ($uniqueVersions.Count -gt 1) {
    Report "FAIL" "one version in all filenames" ($uniqueVersions -join ", ")
}
if ($ExpectedVersion -and $uniqueVersions.Count -eq 1 -and
    $ExpectedVersion -ne $uniqueVersions[0]) {
    Report "FAIL" "expected version" "wanted $ExpectedVersion, filenames say $($uniqueVersions[0])"
}
$version = $ExpectedVersion

# ---- 2. SHA256SUMS -----------------------------------------
if ($found.ContainsKey("SHA256SUMS")) {
    $listed = @{}
    $badLines = 0
    foreach ($line in Get-Content $found["SHA256SUMS"].FullName) {
        if (-not $line.Trim()) { continue }
        if ($line -match "^([0-9a-fA-F]{64})\s+\*?(.+)$") {
            $listed[$Matches[2].Trim()] = $Matches[1].ToLower()
        } else { $badLines++ }
    }
    if ($badLines -gt 0) {
        Report "FAIL" "SHA256SUMS format" "$badLines unparsable line(s)"
    }
    foreach ($label in @("NSIS setup", "MSI", "portable exe", "boc CLI exe")) {
        if (-not $found.ContainsKey($label)) { continue }
        $name = $found[$label].Name
        if (-not $listed.ContainsKey($name)) {
            Report "FAIL" "SHA256SUMS lists $name" "missing line"
            continue
        }
        $actual = (Get-FileHash $found[$label].FullName -Algorithm SHA256).Hash.ToLower()
        if ($actual -eq $listed[$name]) {
            Report "PASS" "SHA256 matches: $name" ""
        } else {
            Report "FAIL" "SHA256 matches: $name" "sums file $($listed[$name]), actual $actual"
        }
    }
    $stray = @($listed.Keys | Where-Object {
        $_ -notin @($files.Name)
    })
    if ($stray.Count -gt 0) {
        Report "FAIL" "SHA256SUMS has no stray entries" ($stray -join ", ")
    }
    if ($listed.Count -ne 4) {
        Report "FAIL" "SHA256SUMS lists exactly 4 artifacts" "lists $($listed.Count)"
    }
}

# ---- 3. PE architecture -------------------------------------
foreach ($label in @("NSIS setup", "portable exe", "boc CLI exe")) {
    if (-not $found.ContainsKey($label)) { continue }
    $machine = Get-PeMachine $found[$label].FullName
    if ($label -eq "NSIS setup") {
        if ($machine -in @(0x014c, 0x8664)) {
            $arch = if ($machine -eq 0x014c) { "x86 bootstrapper" } else { "x64" }
            Report "PASS" "valid PE installer: $($found[$label].Name)" $arch
        } else {
            Report "FAIL" "valid PE installer: $($found[$label].Name)" "invalid or unsupported PE machine"
        }
    } elseif ($machine -eq 0x8664) {
        Report "PASS" "x64 PE: $($found[$label].Name)" ""
    } else {
        Report "FAIL" "x64 PE: $($found[$label].Name)" "not an x64 Windows executable"
    }
}

# ---- throwaway profile for boc doctor + app launch ----------
$tempRoot = Join-Path ([System.IO.Path]::GetTempPath()) `
    ("boc-smoke-" + [System.Guid]::NewGuid().ToString("N"))
$profileDir = Join-Path $tempRoot "profile"
New-Item -ItemType Directory -Force `
    (Join-Path $profileDir "AppData\Roaming"), `
    (Join-Path $profileDir "AppData\Local") | Out-Null
$savedEnv = @{}
foreach ($name in @("APPDATA", "LOCALAPPDATA", "USERPROFILE", "HOME")) {
    $savedEnv[$name] = [System.Environment]::GetEnvironmentVariable($name)
}
$env:APPDATA = Join-Path $profileDir "AppData\Roaming"
$env:LOCALAPPDATA = Join-Path $profileDir "AppData\Local"
$env:USERPROFILE = $profileDir
$env:HOME = $profileDir

try {
    # ---- 4. boc CLI surface ---------------------------------
    if ($found.ContainsKey("boc CLI exe")) {
        $boc = $found["boc CLI exe"].FullName
        foreach ($flag in @("--version", "-V")) {
            $r = Invoke-Exe $boc $flag 30
            $line = ($r.Out.Trim() -split "`r?`n")[0]
            if ($r.ExitCode -eq 0 -and $line -eq "boc $version") {
                Report "PASS" "boc $flag" $line
            } else {
                Report "FAIL" "boc $flag" "exit $($r.ExitCode), output '$line'"
            }
        }
        $r = Invoke-Exe $boc "--help" 30
        $firstScreen = (($r.Out -split "`r?`n") | Select-Object -First 25) -join "`n"
        if ($r.ExitCode -eq 0 -and $firstScreen -match "Quick start" -and
            $firstScreen -match "boc help") {
            Report "PASS" "boc --help first screen" "quick start + boc help pointer"
        } else {
            Report "FAIL" "boc --help first screen" "exit $($r.ExitCode); first lines: $($firstScreen.Substring(0, [Math]::Min(200, $firstScreen.Length)))"
        }
        $r = Invoke-Exe $boc "smoke-test-no-such-command" 30
        if ($r.ExitCode -ne 0) {
            Report "PASS" "boc unknown command refused" "exit $($r.ExitCode)"
        } else {
            Report "FAIL" "boc unknown command refused" "exited 0"
        }
        $r = Invoke-Exe $boc "completions powershell" 30
        if ($r.ExitCode -eq 0 -and $r.Out -match "Register-ArgumentCompleter") {
            Report "PASS" "boc completions powershell" "$($r.Out.Length) chars"
        } else {
            Report "FAIL" "boc completions powershell" "exit $($r.ExitCode)"
        }
        # doctor is read-only, contacts nothing, prints key
        # presence only. Exit 1 means a check failed (a clean
        # temp profile may legitimately warn); parse the JSON
        # and require the version field instead of exit 0.
        $r = Invoke-Exe $boc "doctor --json" 60
        try {
            $doctor = $r.Out | ConvertFrom-Json
            if ($doctor.version -eq $version) {
                Report "PASS" "boc doctor --json (temp profile)" "version $($doctor.version), exit $($r.ExitCode)"
            } else {
                Report "FAIL" "boc doctor --json (temp profile)" "version field '$($doctor.version)'"
            }
        } catch {
            Report "FAIL" "boc doctor --json (temp profile)" "unparsable output, exit $($r.ExitCode)"
        }
    }

    # ---- 5. portable exe version resource -------------------
    if ($found.ContainsKey("portable exe")) {
        $info = [System.Diagnostics.FileVersionInfo]::GetVersionInfo(
            $found["portable exe"].FullName)
        $resource = $info.ProductVersion
        if (-not $resource) { $resource = $info.FileVersion }
        if (-not $resource) {
            Report "SKIP" "portable exe version resource" "none stamped; filename + SHA256 are the proof"
        } elseif ($resource -match "^$([regex]::Escape($version))(\.0)?$") {
            Report "PASS" "portable exe version resource" $resource
        } else {
            Report "FAIL" "portable exe version resource" "resource $resource, filename $version"
        }
    }

    # ---- 6. NSIS install / launch / uninstall ---------------
    if ($SkipInstall) {
        Report "SKIP" "NSIS install/launch/uninstall" "-SkipInstall given"
    } elseif (-not $found.ContainsKey("NSIS setup")) {
        Report "SKIP" "NSIS install/launch/uninstall" "no setup exe staged"
    } else {
        # WebView2 Evergreen runtime presence (per-machine or
        # per-user registration). Missing + no download allowed
        # = skip, never silently hit the network.
        $webview2 = $false
        foreach ($key in @(
            "HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
            "HKLM:\SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
            "HKCU:\SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}")) {
            $pv = (Get-ItemProperty $key -ErrorAction SilentlyContinue).pv
            if ($pv -and $pv -ne "0.0.0.0") { $webview2 = $true }
        }
        if (-not $webview2 -and -not $AllowWebView2Download) {
            Report "SKIP" "NSIS install/launch/uninstall" "WebView2 runtime missing and downloads are off; install WebView2 or pass -AllowWebView2Download"
        } else {
            $installDir = Join-Path $tempRoot "app"
            if ($installDir -match "\s") {
                # NSIS /D= must be last and unquoted; a space in
                # the path breaks it, so refuse rather than guess.
                Report "FAIL" "NSIS install dir" "temp path contains a space: $installDir"
            } else {
                $r = Invoke-Exe $found["NSIS setup"].FullName "/S /D=$installDir" $TimeoutSeconds
                $appExe = @(Get-ChildItem $installDir -Filter "*.exe" -Recurse `
                    -ErrorAction SilentlyContinue |
                    Where-Object { $_.Name -notmatch "uninstall" })
                if ($r.ExitCode -eq 0 -and $appExe.Count -ge 1) {
                    Report "PASS" "NSIS silent install" "$($appExe[0].Name) in temp dir"
                    # Launch against the temp profile; the app
                    # must stay up (first-run wizard). No keys.
                    $proc = Start-Process $appExe[0].FullName -PassThru
                    Start-Sleep -Seconds 8
                    if (-not $proc.HasExited) {
                        Report "PASS" "installed app launches and stays up" "pid $($proc.Id)"
                        Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
                        $proc.WaitForExit(15000) | Out-Null
                    } else {
                        Report "FAIL" "installed app launches and stays up" "exited early, code $($proc.ExitCode)"
                    }
                } else {
                    Report "FAIL" "NSIS silent install" "exit $($r.ExitCode), exes found $($appExe.Count)"
                }
                $uninstaller = @(Get-ChildItem $installDir -Filter "uninstall*.exe" `
                    -ErrorAction SilentlyContinue)
                if ($uninstaller.Count -ge 1) {
                    # NSIS uninstallers copy themselves to temp
                    # and return before finishing; poll the dir.
                    $r = Invoke-Exe $uninstaller[0].FullName "/S" $TimeoutSeconds
                    $deadline = (Get-Date).AddSeconds(60)
                    while ((Test-Path $installDir) -and (Get-Date) -lt $deadline) {
                        $left = @(Get-ChildItem $installDir -Recurse -File `
                            -ErrorAction SilentlyContinue)
                        if ($left.Count -eq 0) { break }
                        Start-Sleep -Seconds 2
                    }
                    $left = @(Get-ChildItem $installDir -Recurse -File `
                        -ErrorAction SilentlyContinue)
                    if ($left.Count -eq 0) {
                        Report "PASS" "NSIS silent uninstall" "install dir emptied"
                    } else {
                        Report "FAIL" "NSIS silent uninstall" "$($left.Count) file(s) left, exit $($r.ExitCode)"
                    }
                } else {
                    Report "FAIL" "NSIS silent uninstall" "no uninstaller in install dir"
                }
            }
        }
    }

    # ---- 7. MSI: inspect only, never install here -----------
    if ($found.ContainsKey("MSI")) {
        $msi = $found["MSI"].FullName
        try {
            $installer = New-Object -ComObject WindowsInstaller.Installer
            $db = $installer.OpenDatabase($msi, 0)  # read-only
            $view = $db.OpenView(
                "SELECT Value FROM Property WHERE Property='ProductVersion'")
            $view.Execute()
            $record = $view.Fetch()
            $msiVersion = $record.StringData(1)
            if ($msiVersion -match "^$([regex]::Escape($version))(\.0)?$") {
                Report "PASS" "MSI ProductVersion (read-only)" $msiVersion
            } else {
                Report "FAIL" "MSI ProductVersion (read-only)" "MSI says $msiVersion, filename $version"
            }
        } catch {
            Report "SKIP" "MSI ProductVersion (read-only)" "Windows Installer COM unavailable: $($_.Exception.Message)"
        }
        Write-Host "  MSI guidance: managed/group-policy route; test on a"
        Write-Host "  disposable VM with: msiexec /i `"$msi`" /qn /norestart"
        Write-Host "  (may prompt for admin - that is expected for MSI;"
        Write-Host "  the NSIS setup above is the no-admin per-user route)."
    }
} finally {
    foreach ($name in $savedEnv.Keys) {
        [System.Environment]::SetEnvironmentVariable($name, $savedEnv[$name])
    }
    Remove-Item $tempRoot -Recurse -Force -ErrorAction SilentlyContinue
}

Write-Host ""
Write-Host "SUMMARY: $($script:Pass) pass, $($script:Fail) fail, $($script:Skip) skip"
if ($script:Fail -gt 0) {
    Write-Host "SMOKE TEST FAILED - do not release these artifacts." -ForegroundColor Red
    exit 1
}
Write-Host "SMOKE TEST PASSED (read any SKIP lines above)." -ForegroundColor Green
exit 0
