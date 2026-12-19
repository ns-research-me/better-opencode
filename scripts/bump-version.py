#!/usr/bin/env python3
"""Flip the release version everywhere it is authoritative.

Round 422: prepared so the owner can choose 1.0.0 instead of
0.1.0 in one command. DRY RUN BY DEFAULT - it prints every
replacement it would make and every remaining old-version
mention it deliberately leaves alone (history, fixtures).
Nothing is written without --apply, and this script never
publishes, tags, signs or uploads anything.

Usage:
    python3 scripts/bump-version.py --to 1.0.0            # dry run
    python3 scripts/bump-version.py --to 1.0.0 --apply    # write

After --apply, regenerate the lockfiles and re-run the gates
(the script prints the exact commands):
    cargo check --workspace          # root Cargo.lock
    cargo check --manifest-path src-tauri/Cargo.toml
    cargo test --workspace && node --test "tests/ui/*.test.mjs"
"""
import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# (file, [(regex with one capture group = old version, why), ...])
# Only authoritative/current-version spots. Historical round
# entries (CHANGELOG, README round table, PARITY, RELEASING
# discussion), version-compare test fixtures in core, and
# screenshot fixture Cargo.tomls keep the old string on purpose;
# the leftover scan below lists them for a human glance.
RULES = [
    ("Cargo.toml", [
        (r'(?m)^version = "({old})"$', "workspace version (boc --version)"),
    ]),
    ("src-tauri/Cargo.toml", [
        (r'(?m)^version = "({old})"$', "desktop shell crate version"),
    ]),
    ("src-tauri/tauri.conf.json", [
        (r'"version": "({old})"', "Tauri bundle version / artifact names"),
    ]),
    ("README.md", [
        (r'_({old})_x64', "Install-section artifact filenames"),
    ]),
    ("docs/RELEASE-NOTES-DRAFT.md", [
        (r'_({old})_x64', "release artifact filenames"),
        (r'(?m)^## Better OpenCode ({old}) ', "release heading"),
        (r'version below \(`({old})`\)', "draft placeholder note"),
    ]),
    ("docs/CODE-SIGNING.md", [
        (r'Version: \*\*({old})\*\*', "signing policy version"),
    ]),
    ("ui/app.js", [
        (r'current_version: "({old})"', "DEMO update-check mock"),
        (r'does not mean ({old}) is the latest', "DEMO update prose"),
    ]),
    ("tests/ui/windows-ci-build.test.mjs", [
        (r'assert\.equal\(tauri\.version, "({old})"\)',
         "Tauri version assertion"),
    ]),
    ("tests/ui/update-status.test.mjs", [
        (r'current_version: "({old})"', "update fixture current version"),
    ]),
    ("tests/ui/update-slash.test.mjs", [
        (r'current_version: "({old})"', "update fixture current version"),
        (r'latest_version: "({old})"',
         "up-to-date fixture (latest == current)"),
        # Round 424 rehearsal found these prose assertions
        # (escaped dots in regex literals) were missed.
        (r'running ((?:\d+\\\.){{2}}\d+)', "running-version prose assertion"),
        (r'manifest lists ((?:\d+\\\.){{2}}\d+)',
         "manifest-version prose assertion"),
    ]),
    ("tests/ui/release-smoke-version.test.mjs", [
        (r'assert\.equal\(tauri\.version, "({old})"\)',
         "Tauri version assertion (round 424 rehearsal)"),
    ]),
]

SKIP_DIRS = {"target", "site", ".tmp-build", ".git", "__pycache__",
             "screenshots", "node_modules"}
TEXT_SUFFIXES = {".md", ".toml", ".json", ".js", ".mjs", ".rs",
                 ".yml", ".yaml", ".ps1", ".bat", ".py", ".html",
                 ".css", ".txt", ".lock"}


def current_version():
    text = (ROOT / "Cargo.toml").read_text()
    m = re.search(r'(?m)^version = "(\d+\.\d+\.\d+)"$', text)
    if not m:
        sys.exit("cannot find workspace version in Cargo.toml")
    return m.group(1)


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--to", required=True,
                    help="new version, e.g. 1.0.0")
    ap.add_argument("--apply", action="store_true",
                    help="write the changes (default: dry run)")
    args = ap.parse_args()
    if not re.fullmatch(r"\d+\.\d+\.\d+", args.to):
        sys.exit(f"--to {args.to!r} is not a plain X.Y.Z version")
    old = current_version()
    if old == args.to:
        sys.exit(f"already at {old}; nothing to do")
    mode = "APPLY" if args.apply else "DRY RUN (nothing written)"
    print(f"{mode}: {old} -> {args.to}\n")

    total = 0
    missing = []
    for rel, rules in RULES:
        path = ROOT / rel
        text = path.read_text()
        new_text = text
        for pattern, why in rules:
            regex = re.compile(pattern.format(old=re.escape(old)))
            hits = regex.findall(new_text)
            if not hits:
                missing.append(f"{rel}: no match for {why}")
                continue
            total += len(hits)
            print(f"  {rel}: {len(hits)}x {why}")
            def repl(m):
                # Regex-literal captures carry escaped dots;
                # keep them escaped in the replacement.
                new = (args.to.replace(".", r"\.")
                       if r"\." in m.group(1) else args.to)
                return m.group(0).replace(m.group(1), new)
            new_text = regex.sub(repl, new_text)
        if args.apply and new_text != text:
            path.write_text(new_text)

    if missing:
        print("\nMISSING (a rule found nothing - investigate):")
        for line in missing:
            print(f"  {line}")
    print(f"\n{total} replacement(s) in {len(RULES)} files.")

    # Leftover scan: every other old-version mention, so the
    # human can confirm each is history/fixture, not a miss.
    # In --apply mode this runs after writing, so only true
    # leftovers remain; in dry-run mode rule files still show.
    rule_files = {rel for rel, _ in RULES}
    print(f"\nRemaining '{old}' mentions left alone on purpose")
    print("(history, fixtures, discussion - eyeball this list):")
    leftovers = 0
    for path in sorted(ROOT.rglob("*")):
        if not path.is_file() or path.suffix not in TEXT_SUFFIXES:
            continue
        rel = path.relative_to(ROOT).as_posix()
        if any(part in SKIP_DIRS for part in path.parts):
            continue
        if rel in ("scripts/bump-version.py",):
            continue
        try:
            count = path.read_text(errors="ignore").count(old)
        except OSError:
            continue
        if count:
            leftovers += count
            note = " (rule file: historical lines)" \
                if rel in rule_files else ""
            print(f"  {rel}: {count}{note}")
    print(f"{leftovers} leftover mention(s). Cargo.lock files are "
          "regenerated, not edited (commands below).")

    print("\nAfter --apply, run:")
    print("  cargo check --workspace")
    print("  cargo check --manifest-path src-tauri/Cargo.toml"
          "  # may need webkit2gtk locally; CI regenerates too")
    print('  cargo test --workspace && node --test "tests/ui/*.test.mjs"')
    print("  # then update docs/RELEASING.md version discussion"
          " by hand (it argues 0.1.0 vs 1.0.0).")
    if missing:
        sys.exit(1)


if __name__ == "__main__":
    main()
