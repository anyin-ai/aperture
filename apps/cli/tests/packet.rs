#![cfg(feature = "development")]

use std::fs;
use std::path::Path;
use std::process::Command;

#[test]
fn default_packet_recomputes_instead_of_reading_cached_scorecard() {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let binary = fs::canonicalize(env!("CARGO_BIN_EXE_aperture")).unwrap();
    let script = r#"
import assert from "node:assert/strict";
import { readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { checkout } from "./tests/acceptance/001-delivery-tooling/checkout.ts";

const repo = checkout(["001-good"]);
try {
  const head = repo.git("rev-parse", "HEAD");
  const cardPath = join(repo.root, "specs/001-good/verification.json");
  writeFileSync(cardPath, "{bad");

  const ret = repo.aperture("dev", "verify", "spec", "good", "--packet");
  assert.match(ret.stdout, /## 1\. Outcome/);
  assert.match(ret.stdout, /## 8\. Scorecard and provenance/);
  assert.ok(ret.stdout.includes(head), `packet missing commit ${head}:\n${ret.stdout}`);

  const card = JSON.parse(readFileSync(cardPath, "utf8"));
  assert.equal(card.spec, "001-good");
  assert.equal(card.commit, head);
  assert.equal(card.entries.length, 10);
} finally {
  rmSync(repo.parent, { recursive: true, force: true });
}
"#;

    let output = Command::new("node")
        .args(["--input-type=module", "-e", script])
        .current_dir(workspace)
        .env("ACCEPTANCE_APERTURE", binary)
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "packet regression failed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}
