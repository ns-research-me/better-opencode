/* R10-06 (doc-consistency): after v0.1.0 shipped unsigned, three docs still
 * described the project as unreleased/unpublished. Pin the current status
 * so release docs cannot silently drift back. */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");

test("R10-06: release-status wording matches the published unsigned v0.1.0", () => {
  const contributing = read("CONTRIBUTING.md");
  assert.match(contributing, /v0\.1\.0 is released/i);
  assert.doesNotMatch(contributing, /not released yet/i);
  const signing = read("docs/CODE-SIGNING.md");
  assert.match(signing, /v0\.1\.0[\s\S]{0,120}unsigned/i);
  assert.doesNotMatch(signing, /pre-release and unpublished/i);
  assert.match(read("README.md"), /v0\.1\.0 release asset/i);
});
