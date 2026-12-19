#!/usr/bin/env bash
# Create the GitHub Release for a staged dist/ set — PREPARED,
# NOT RUN. Round 424: release-day automation so the manual step
# in docs/RELEASING.md is one reviewed command, not improvised
# clicking. DRY RUN BY DEFAULT: prints the exact gh command and
# the generated notes, changes nothing anywhere. Only
# --execute (after the owner's explicit go, repo published,
# tag pushed, artifacts smoke-tested) creates the release.
#
#   scripts/release-github.sh --repo <owner>/<repo> [--dist dist]
#   scripts/release-github.sh --repo <owner>/<repo> --execute
#
# Guarantees:
# - exactly the 5 staged assets (setup, MSI, portable, boc,
#   SHA256SUMS.txt), names derived from tauri.conf.json;
# - SHA256SUMS.txt verified against the files before anything;
# - notes generated from docs/RELEASE-NOTES-DRAFT.md with the
#   DRAFT header + pre-ship checklist stripped and hero images
#   swapped to raw.githubusercontent.com URLs; refuses if any
#   DRAFT/placeholder marker survives;
# - tag is v<version> and --verify-tag is always passed, so the
#   tag must already exist on the remote (push it first:
#   git tag v0.1.0 && git push origin v0.1.0) — gh never
#   invents a tag pointing at the wrong commit;
# - refuses if a release for the tag already exists: assets are
#   NEVER replaced/clobbered (ship a new patch version instead,
#   per docs/RELEASING.md rollback rule).
set -euo pipefail
cd "$(dirname "$0")/.."

REPO="" DIST="dist" EXECUTE=0 NOTES_OUT=""
while [ $# -gt 0 ]; do
  case "$1" in
    --repo) REPO="$2"; shift 2 ;;
    --dist) DIST="$2"; shift 2 ;;
    --notes-out) NOTES_OUT="$2"; shift 2 ;;
    --execute) EXECUTE=1; shift ;;
    *) echo "unknown arg: $1" >&2; exit 2 ;;
  esac
done
[ -n "$REPO" ] || { echo "--repo <owner>/<repo> is required" >&2; exit 2; }
case "$REPO" in */*) ;; *) echo "--repo must be <owner>/<repo>" >&2; exit 2 ;; esac

# productName contains spaces — read fields on separate lines.
{ IFS= read -r PRODUCT; IFS= read -r VERSION; } <<EOF
$(python3 -c "import json;c=json.load(open('src-tauri/tauri.conf.json'));print(c['productName']);print(c['version'])")
EOF
SLUG="$(printf '%s' "$PRODUCT" | sed -E 's/[^A-Za-z0-9]+/-/g; s/^-+//; s/-+$//')"
TAG="v$VERSION"
ASSETS=(
  "$DIST/${SLUG}_${VERSION}_x64-setup.exe"
  "$DIST/${SLUG}_${VERSION}_x64_en-US.msi"
  "$DIST/${SLUG}_${VERSION}_x64-portable.exe"
  "$DIST/boc_${VERSION}_x64.exe"
  "$DIST/SHA256SUMS.txt"
)
for a in "${ASSETS[@]}"; do
  [ -f "$a" ] || { echo "missing staged asset: $a" >&2; exit 1; }
done
count="$(find "$DIST" -maxdepth 1 -type f | wc -l)"
[ "$count" -eq 5 ] || { echo "$DIST holds $count files, expected exactly 5" >&2; exit 1; }
(cd "$DIST" && sha256sum -c SHA256SUMS.txt >/dev/null) \
  || { echo "SHA256SUMS.txt does not match the staged files" >&2; exit 1; }
echo "assets: 5/5 present, SHA256SUMS verified"

# Notes: strip everything through the first --- (DRAFT header),
# drop the pre-ship checklist tail and the hero-image HTML
# comment, swap repo-relative screenshots for raw URLs.
NOTES="${NOTES_OUT:-$(mktemp /tmp/release-notes-XXXXXX.md)}"
python3 - "$REPO" > "$NOTES" <<'PY'
import re, sys
repo = sys.argv[1]
text = open("docs/RELEASE-NOTES-DRAFT.md").read()
body = text.split("\n---\n", 1)[1]
body = body.split("### Before this draft can ship")[0]
body = re.sub(r"<!-- Hero screenshots.*?-->\n", "", body, flags=re.S)
body = body.replace("(screenshots/",
    f"(https://raw.githubusercontent.com/{repo}/main/docs/screenshots/")
# Relative doc links would 404 on a release page.
body = re.sub(r"\]\(([A-Z-]+\.md)\)",
              rf"](https://github.com/{repo}/blob/main/docs/\1)", body)
body = body.replace("Windows downloads (exact filenames; the name/version are still\nplaceholders — see the checklist below):",
                    "Windows downloads:")
for marker in ("DRAFT", "<owner>", "placeholders", "Before this draft"):
    if marker in body:
        sys.exit(f"notes still contain {marker!r} — fix the draft first")
print(body.strip() + "\n")
PY
echo "notes: $NOTES (DRAFT header/checklist stripped, hero URLs swapped)"

CMD=(gh release create "$TAG" "${ASSETS[@]}"
     --repo "$REPO"
     --title "$PRODUCT $VERSION"
     --notes-file "$NOTES"
     --verify-tag)
printf 'command: %s\n' "${CMD[*]}"

if [ "$EXECUTE" -ne 1 ]; then
  echo "DRY RUN — nothing created. Re-run with --execute only after"
  echo "the owner's go, with tag $TAG already pushed (--verify-tag"
  echo "requires it) and the smoke step green on these exact files."
  exit 0
fi
if gh release view "$TAG" --repo "$REPO" >/dev/null 2>&1; then
  echo "release $TAG already exists — refusing to replace assets." >&2
  echo "Ship a new patch version instead (docs/RELEASING.md)." >&2
  exit 1
fi
"${CMD[@]}"
echo "release $TAG created on $REPO with 5 assets."
