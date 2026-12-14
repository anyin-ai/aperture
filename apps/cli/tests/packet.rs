#![cfg(feature = "development")]

use std::fs;
use std::path::Path;
use std::process::Command;

fn run_node_script(script: &str) {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let binary = fs::canonicalize(env!("CARGO_BIN_EXE_aperture")).unwrap();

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

#[test]
fn default_packet_recomputes_instead_of_reading_cached_scorecard() {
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

    run_node_script(script);
}

#[test]
fn default_packet_reruns_when_unit_report_changes_without_changing_head() {
    let script = r#"
import assert from "node:assert/strict";
import { readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { checkout } from "./tests/acceptance/001-delivery-tooling/checkout.ts";

const repo = checkout(["001-good"]);
try {
  const head = repo.git("rev-parse", "HEAD");
  const cardPath = join(repo.root, "specs/001-good/verification.json");
  const unitReportPath = join(repo.root, "reports/unit/greeter.xml");

  repo.aperture("dev", "verify", "spec", "good", "--json");
  const initialCard = JSON.parse(readFileSync(cardPath, "utf8"));
  assert.equal(initialCard.commit, head);
  const initialUnit = initialCard.entries.find((entry) => entry.check === "unit");
  assert.equal(initialUnit?.status, "pass");
  assert.equal(initialUnit?.metric, "3 of 3 passed");

  writeFileSync(
    unitReportPath,
    `<?xml version="1.0" encoding="UTF-8"?>
<testsuites tests="3" failures="1">
  <testsuite name="suite" tests="3" failures="1">
    <testcase name="greeting_says_hello" classname="greeter::domain" time="0.1"></testcase>
    <testcase name="greeting_names_the_person" classname="greeter::domain" time="0.1"></testcase>
    <testcase name="an_empty_name_is_refused" classname="greeter::domain" time="0.1">
      <failure message="empty name was accepted">assertion failed</failure>
    </testcase>
  </testsuite>
</testsuites>
`,
  );
  assert.equal(repo.git("rev-parse", "HEAD"), head);

  const ret = repo.aperture("dev", "verify", "spec", "good", "--packet");
  assert.notEqual(ret.status, 0);
  assert.match(ret.stdout, /## 1\. Outcome/);
  assert.match(ret.stdout, /## 8\. Scorecard and provenance/);
  assert.ok(ret.stdout.includes(head), `packet missing commit ${head}:\n${ret.stdout}`);
  assert.match(ret.stdout, /\| `unit` \| fail \| 2 of 3 passed \|/);

  const card = JSON.parse(readFileSync(cardPath, "utf8"));
  assert.equal(card.spec, "001-good");
  assert.equal(card.commit, head);
  assert.equal(card.status, "fail");
  const unit = card.entries.find((entry) => entry.check === "unit");
  assert.equal(unit?.status, "fail");
  assert.equal(unit?.metric, "2 of 3 passed");
} finally {
  rmSync(repo.parent, { recursive: true, force: true });
}
"#;

    run_node_script(script);
}
