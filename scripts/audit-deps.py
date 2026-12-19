#!/usr/bin/env python3
"""Dependency vulnerability check for both Cargo.lock files.

Queries the OSV database (https://osv.dev, which mirrors RustSec
advisories for crates.io) for every locked package. This is a
no-install fallback for `cargo audit`; when cargo-audit is available
prefer it (`cargo audit` in the repo root and in src-tauri/), since it
also checks the local advisory DB checkout and yanked crates.

Usage: python3 scripts/audit-deps.py [--json]
Exit: 0 = no known vulnerabilities, 1 = vulnerabilities found,
      2 = could not check (network/parse error) -- never a silent pass.
"""
import json
import sys
import tomllib
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LOCKFILES = [ROOT / "Cargo.lock", ROOT / "src-tauri" / "Cargo.lock"]
OSV_BATCH = "https://api.osv.dev/v1/querybatch"

# Known unmaintained (not exploitable-vulnerability) advisories with
# no fixed upgrade, accepted explicitly so CI does not stay red for
# them (round 419): zbus_names/zvariant/zvariant_derive enter only
# via keyring -> Secret Service on Linux; they are not compiled into
# the Windows build. Reported as WARN on every run, never silently
# dropped. Any other advisory still fails. See docs/DEPENDENCIES.md.
KNOWN_UNMAINTAINED = {
    "RUSTSEC-2026-0370",
    "RUSTSEC-2026-0371",
    "RUSTSEC-2026-0372",
}


def locked_packages(path):
    data = tomllib.loads(path.read_text())
    pkgs = []
    for pkg in data.get("package", []):
        # Skip workspace/path crates (no registry source).
        if "source" not in pkg:
            continue
        pkgs.append((pkg["name"], pkg["version"]))
    return pkgs


def query_osv(packages):
    """packages: list[(name, version)] -> list of vuln-id lists, same order."""
    results = []
    for i in range(0, len(packages), 500):  # OSV batch limit is 1000
        chunk = packages[i : i + 500]
        body = json.dumps(
            {
                "queries": [
                    {
                        "package": {"name": name, "ecosystem": "crates.io"},
                        "version": version,
                    }
                    for name, version in chunk
                ]
            }
        ).encode()
        req = urllib.request.Request(
            OSV_BATCH, data=body, headers={"Content-Type": "application/json"}
        )
        with urllib.request.urlopen(req, timeout=60) as resp:
            payload = json.load(resp)
        for entry in payload.get("results", []):
            results.append([v["id"] for v in entry.get("vulns", [])])
    if len(results) != len(packages):
        raise RuntimeError(
            f"OSV returned {len(results)} results for {len(packages)} queries"
        )
    return results


def main():
    as_json = "--json" in sys.argv[1:]
    report = {}
    total = 0
    findings = 0
    warnings = 0
    try:
        for lock in LOCKFILES:
            pkgs = locked_packages(lock)
            vulns = query_osv(pkgs)
            hits = []
            warns = []
            for (n, v), ids in zip(pkgs, vulns):
                bad = [i for i in ids if i not in KNOWN_UNMAINTAINED]
                known = [i for i in ids if i in KNOWN_UNMAINTAINED]
                if bad:
                    hits.append({"name": n, "version": v, "vulns": bad})
                if known:
                    warns.append({"name": n, "version": v, "vulns": known})
            report[str(lock.relative_to(ROOT))] = {
                "packages_checked": len(pkgs),
                "vulnerable": hits,
                "known_unmaintained": warns,
            }
            total += len(pkgs)
            findings += len(hits)
            warnings += len(warns)
    except Exception as exc:  # network down etc: say so, exit 2
        print(f"audit-deps: COULD NOT CHECK ({exc})", file=sys.stderr)
        return 2
    if as_json:
        print(json.dumps(report, indent=2))
    else:
        for lock, info in report.items():
            print(f"{lock}: {info['packages_checked']} registry packages checked")
            for hit in info["vulnerable"]:
                print(
                    f"  VULNERABLE {hit['name']} {hit['version']}: "
                    + ", ".join(hit["vulns"])
                )
            for hit in info["known_unmaintained"]:
                print(
                    f"  WARN known-unmaintained {hit['name']} {hit['version']}: "
                    + ", ".join(hit["vulns"])
                    + " (accepted, no fix; docs/DEPENDENCIES.md)"
                )
        if findings:
            print(f"{findings} vulnerable package(s) of {total} checked (OSV/RustSec)")
        else:
            print(
                f"no known vulnerabilities in {total} checked packages "
                f"(OSV/RustSec; {warnings} known-unmaintained warning(s))"
            )
    return 1 if findings else 0


if __name__ == "__main__":
    sys.exit(main())
