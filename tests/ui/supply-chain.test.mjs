/* Finding F-03: workflow actions were referenced by mutable tags/branches
 * (actions/checkout@v4, dtolnay/rust-toolchain@stable, ...), and there was no
 * permanent security CI. Pin every action to a full commit SHA, attest the
 * built release assets, and keep the security workflow wired to checks that
 * run locally too (gitleaks, Semgrep, OSV/RustSec, cargo-deny, tests). */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const workflowDir = join(root, ".github", "workflows");
const workflows = readdirSync(workflowDir).filter((f) => f.endsWith(".yml"));

test("F-03: every workflow action is pinned to a 40-hex commit SHA", () => {
  let seen = 0;
  for (const file of workflows) {
    const text = read(`.github/workflows/${file}`);
    for (const line of text.split("\n")) {
      const m = line.match(/^\s*(?:-\s*)?uses:\s*([^\s#]+)/);
      if (!m) continue;
      const ref = m[1].replace(/^["']|["']$/g, "");
      if (ref.startsWith("./")) continue;
      seen += 1;
      assert.match(ref, /^[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+@[0-9a-f]{40}$/,
        `${file}: unpinned action ${ref}`);
      assert.match(line, /#\s+\S/, `${file}: pin ${ref} needs a version comment`);
    }
  }
  assert.ok(seen >= 15, `expected pinned actions, saw ${seen}`);
});

test("F-03: release workflow attests staged artifacts from SHA256SUMS", () => {
  const release = read(".github/workflows/release.yml");
  assert.match(release, /id-token: write/);
  assert.match(release, /attestations: write/);
  assert.match(release,
    /uses: actions\/attest-build-provenance@4d101475d8b20a2381f78447822ac1eab6504dd8 # v4/);
  assert.match(release, /subject-checksums: dist\/SHA256SUMS\.txt/);
  assert.match(release, /gh attestation verify/);
  assert.match(release, /Sign with SignPath \(placeholder/);
});

test("F-03: security workflow runs secret, SAST, dependency and test gates", () => {
  const sec = read(".github/workflows/security.yml");
  assert.match(sec, /^name: Security$/m);
  assert.match(sec, /^\s*pull_request:/m);
  assert.match(sec, /^\s*schedule:/m);
  assert.match(sec, /cron: "0 4 \* \* 1"/);
  assert.match(sec, /permissions:\n\s+contents: read/);
  for (const gate of ["gitleaks", "semgrep", "audit-deps.py",
    "cargo-deny-action", "check-shell-stub.py", "tests/ui/\\*\\.test\\.mjs"]) {
    assert.match(sec, new RegExp(gate), `security workflow missing ${gate}`);
  }
  assert.match(sec, /ver=8\.30\.1/);
  assert.match(sec, /semgrep==1\.190\.0/);
  // R11-03: Semgrep skips files >1 MiB by default; ui/app.js is ~2.1 MiB.
  assert.match(sec, /--max-target-bytes 3000000/);
  // Allowlist must stay narrow and documented.
  const gl = read(".gitleaks.toml");
  assert.match(gl, /\[\[?extend\]?\]\nuseDefault = true/);
  assert.match(gl, /Firecrawl\/Perplexity/);
  assert.match(gl, /pasted-key-marker-410/);
  const deny = read("deny.toml");
  assert.match(deny, /RUSTSEC-2026-0371/);
  assert.match(deny, /unknown-registry = "deny"/);
  assert.match(deny, /unknown-git = "deny"/);
});
