/* Round 424: release creation automation prep. The script is
 * dry-run by default and has never run with --execute; these
 * assertions pin its safety contract. */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const script = read("scripts/release-github.sh");
const releasing = read("docs/RELEASING.md");

test("release-github: dry-run default, verify-tag, never clobber", () => {
  assert.match(script, /DRY RUN BY DEFAULT/);
  assert.match(script, /EXECUTE=0/);
  assert.match(script, /--verify-tag/);
  assert.match(script, /gh release create/);
  assert.doesNotMatch(script, /--clobber/);
  assert.match(script, /already exists — refusing to replace assets/);
  assert.match(script, /TAG="v\$VERSION"/);
  /* Exactly the 5 staged assets, hashes verified first. */
  for (const name of ["_x64-setup.exe", "_x64_en-US.msi",
      "_x64-portable.exe", "boc_${VERSION}_x64.exe", "SHA256SUMS.txt"]) {
    assert.ok(script.includes(name), name);
  }
  assert.match(script, /sha256sum -c SHA256SUMS\.txt/);
  assert.match(script, /expected exactly 5/);
  /* Notes: DRAFT header/checklist stripped, hero + doc links
     swapped to absolute URLs, leftovers refuse the release. */
  assert.match(script, /RELEASE-NOTES-DRAFT\.md/);
  assert.match(script, /raw\.githubusercontent\.com/);
  assert.match(script, /Before this draft can ship/);
  assert.match(script, /notes still contain/);
});

test("RELEASING documents the script + tag-first sequence", () => {
  assert.match(releasing, /scripts\/release-github\.sh/);
  assert.match(releasing, /--verify-tag/);
  assert.match(releasing, /never replace/);
});
