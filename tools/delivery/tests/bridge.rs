use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use aperture_delivery::acceptance;
use aperture_delivery::check::{self, Checker};
use aperture_delivery::lock::{self, Lock, LockedTest, Retired};
use aperture_delivery::repo::{Repo, SpecDir};

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

fn repo_with_tooling(root: &Path) -> Repo {
    Repo::new(root.to_path_buf(), Some(workspace_root()))
}

#[test]
fn bridge_handles_wrapped_calls_comments_crlf_and_exact_tag_boundaries() {
    let dir = tempfile::tempdir().unwrap();
    let test_dir = dir.path().join("tests/acceptance/001-good");
    std::fs::create_dir_all(&test_dir).unwrap();
    let text = concat!(
        "/*\ntest(\"@AC-9 commented\", async () => {});\n*/\n",
        "// test(\"@AC-8 line commented\", async () => {});\n",
        "void test(\"@AC-1 wrapped\", () => {});\r\n",
        "void (test)(\"@AC-4 parenthesized\", () => {});\r\n",
        "const other = \"\\\r\n",
        "test('@AC-2 inside crlf string', () => {});\";\r\n",
        "for (const row of [1, 2]) { (test(`@AC-3 row ${row}`, () => {})); }\r\n",
        "test(\"@AC-5-greeting hyphen boundary\", () => {});\r\n",
        "test(\"foo@AC-6 prefix boundary\", () => {});\r\n",
    );
    std::fs::write(test_dir.join("cases.spec.ts"), text).unwrap();

    let repo = repo_with_tooling(dir.path());
    let spec = SpecDir::parse("001-good").unwrap();
    let cases = acceptance::cases(&repo, &spec).unwrap();
    let summary: Vec<(usize, Vec<String>)> = cases
        .iter()
        .map(|case| (case.line, case.tags.clone()))
        .collect();
    assert_eq!(
        summary,
        vec![
            (5, vec!["@AC-1".into()]),
            (6, vec!["@AC-4".into()]),
            (9, vec!["@AC-3".into()]),
            (10, vec![]),
            (11, vec![]),
        ]
    );
}

#[test]
fn bridge_ignores_template_substitution_tags_and_resolves_constant_titles() {
    let dir = tempfile::tempdir().unwrap();
    let test_dir = dir.path().join("tests/acceptance/001-good");
    std::fs::create_dir_all(&test_dir).unwrap();
    let text = concat!(
        "const title = \"@AC-1 greeting\";\n",
        "const tag = \"@AC-2\";\n",
        "let dynamicFlag = false;\n",
        "test(title, async () => {});\n",
        "test(`${tag} from const`, async () => {});\n",
        "test(`${false ? \"@AC-3\" : \"smoke\"}`, async () => {});\n",
        "test(`${dynamicFlag ? \"@AC-4\" : \"smoke\"}`, async () => {});\n",
        "test(`@AC-5 ${dynamicFlag ? \"a\" : \"b\"}`, async () => {});\n",
    );
    std::fs::write(test_dir.join("titles.spec.ts"), text).unwrap();

    let repo = repo_with_tooling(dir.path());
    let spec = SpecDir::parse("001-good").unwrap();
    let cases = acceptance::cases(&repo, &spec).unwrap();
    let summary: Vec<(String, Vec<String>)> = cases
        .iter()
        .map(|case| (case.title.clone(), case.tags.clone()))
        .collect();
    assert_eq!(
        summary,
        vec![
            ("@AC-1 greeting".into(), vec!["@AC-1".into()]),
            ("@AC-2 from const".into(), vec!["@AC-2".into()]),
            ("smoke".into(), vec![]),
            ("${dynamicFlag ? \"@AC-4\" : \"smoke\"}".into(), vec![]),
            (
                "@AC-5 ${dynamicFlag ? \"a\" : \"b\"}".into(),
                vec!["@AC-5".into()],
            ),
        ]
    );
}

#[test]
fn terminal_replacement_requires_case_and_lock_to_name_the_same_file() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("docs")).unwrap();
    std::fs::create_dir_all(root.join("specs/001-a")).unwrap();
    std::fs::create_dir_all(root.join("specs/002-b")).unwrap();
    std::fs::create_dir_all(root.join("specs/003-c")).unwrap();
    std::fs::create_dir_all(root.join("tests/acceptance/001-a")).unwrap();
    std::fs::create_dir_all(root.join("tests/acceptance/002-b")).unwrap();
    std::fs::create_dir_all(root.join("tests/acceptance/003-c")).unwrap();
    std::fs::copy(
        workspace_root().join("docs/glossary.md"),
        root.join("docs/glossary.md"),
    )
    .unwrap();

    let a_file = "tests/acceptance/001-a/ac-1.spec.ts";
    let b_file = "tests/acceptance/002-b/ac-1.spec.ts";
    let c_current = "tests/acceptance/003-c/current.spec.ts";
    let c_old = "tests/acceptance/003-c/old.spec.ts";
    std::fs::write(root.join(a_file), "test(\"@AC-1 a\", async () => {});\n").unwrap();
    std::fs::write(root.join(b_file), "test(\"@AC-1 b\", async () => {});\n").unwrap();
    std::fs::write(root.join(c_current), "test(\"@AC-2 c\", async () => {});\n").unwrap();
    let a_sha = lock::sha256(&root.join(a_file)).unwrap();
    let b_sha = lock::sha256(&root.join(b_file)).unwrap();
    let c_sha = lock::sha256(&root.join(c_current)).unwrap();

    let spec_a = "# 001\n\n## Risk tier\n\nTier 1.\n\n## Supersedes\n\nNone.\n\n## Scenarios\n\n```gherkin\n@AC-1 @persona-developer\nScenario: a\n  When x\n  Then output y\n```\n";
    let spec_b = "# 002\n\n## Risk tier\n\nTier 1.\n\n## Supersedes\n\n- `001-a @AC-1`. Replaced by `@AC-1`.\n\n## Scenarios\n\n```gherkin\n@AC-1 @persona-developer\nScenario: b\n  When x\n  Then output y\n```\n";
    let spec_c = "# 003\n\n## Risk tier\n\nTier 1.\n\n## Supersedes\n\n- `002-b @AC-1`. Replaced by `@AC-2`.\n\n## Scenarios\n\n```gherkin\n@AC-2 @persona-developer\nScenario: c\n  When x\n  Then output y\n```\n";
    std::fs::write(root.join("specs/001-a/spec.md"), spec_a).unwrap();
    std::fs::write(root.join("specs/002-b/spec.md"), spec_b).unwrap();
    std::fs::write(root.join("specs/003-c/spec.md"), spec_c).unwrap();
    std::fs::write(root.join("specs/001-a/verification.md"), "pass\n").unwrap();
    std::fs::write(root.join("specs/002-b/verification.md"), "pass\n").unwrap();
    std::fs::write(root.join("specs/003-c/verification.md"), "pass\n").unwrap();

    let repo = repo_with_tooling(root);
    let make_lock = |spec: &str, tests: Vec<LockedTest>, retires: Vec<Retired>| Lock {
        version: 1,
        spec: spec.into(),
        base: "a".repeat(40),
        runner: "@playwright/test 1.65.2".into(),
        harness: BTreeMap::new(),
        tests,
        retires,
        support: BTreeMap::new(),
    };
    make_lock(
        "001-a",
        vec![LockedTest {
            file: a_file.into(),
            scenario: "@AC-1".into(),
            sha256: a_sha.clone(),
        }],
        vec![],
    )
    .write(&repo, &SpecDir::parse("001-a").unwrap())
    .unwrap();
    make_lock(
        "002-b",
        vec![LockedTest {
            file: b_file.into(),
            scenario: "@AC-1".into(),
            sha256: b_sha.clone(),
        }],
        vec![Retired {
            scenario: "001-a @AC-1".into(),
            file: a_file.into(),
            sha256: a_sha,
            replacement: Some(b_file.into()),
        }],
    )
    .write(&repo, &SpecDir::parse("002-b").unwrap())
    .unwrap();
    make_lock(
        "003-c",
        vec![LockedTest {
            file: c_old.into(),
            scenario: "@AC-2".into(),
            sha256: c_sha,
        }],
        vec![Retired {
            scenario: "002-b @AC-1".into(),
            file: b_file.into(),
            sha256: b_sha,
            replacement: Some(c_old.into()),
        }],
    )
    .write(&repo, &SpecDir::parse("003-c").unwrap())
    .unwrap();

    let checker = Checker::new(&repo).unwrap();
    let report = checker.check(&SpecDir::parse("002-b").unwrap()).unwrap();
    assert!(
        report.findings.iter().any(|f| {
            f.check == check::INTEGRITY
                && f.message
                    .contains("terminal replacement 003-c @AC-2 is missing an active locked")
        }),
        "{:?}",
        report.findings
    );
}

#[test]
fn suite_matches_rust_heading_fence_grammar_and_validates_lock_shape() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("specs/001-a")).unwrap();
    std::fs::create_dir_all(root.join("specs/002-b")).unwrap();
    std::fs::create_dir_all(root.join("specs/003-bad")).unwrap();
    std::fs::create_dir_all(root.join("tests/acceptance/001-a")).unwrap();
    std::fs::create_dir_all(root.join("tests/acceptance/002-b")).unwrap();

    let a_file = "tests/acceptance/001-a/ac-1.spec.ts";
    let b_file = "tests/acceptance/002-b/ac-1.spec.ts";
    std::fs::write(root.join(a_file), "test(\"@AC-1 a\", async () => {});\n").unwrap();
    std::fs::write(root.join(b_file), "test(\"@AC-1 b\", async () => {});\n").unwrap();
    let a_sha = lock::sha256(&root.join(a_file)).unwrap();
    let b_sha = lock::sha256(&root.join(b_file)).unwrap();

    std::fs::write(
        root.join("specs/001-a/spec.md"),
        "# 001\n\n## Scenarios\n\n```gherkin title\n@AC-1 @persona-developer\nScenario: a\n```\n",
    )
    .unwrap();
    std::fs::write(
        root.join("specs/002-b/spec.md"),
        "# 002\n\n## Supersedes ##\n\n```markdown\n- example @AC-9. Replaced by @AC-1.\n```\n\n- `001-a @AC-1`. Replaced by `@AC-1`.\n\n## Scenarios\n\n```gherkin title\n@AC-1 @persona-developer\nScenario: b\n```\n",
    )
    .unwrap();
    std::fs::write(root.join("specs/001-a/verification.md"), "pass\n").unwrap();
    std::fs::write(root.join("specs/002-b/verification.md"), "pass\n").unwrap();
    std::fs::write(root.join("specs/003-bad/spec.md"), "# 003\n").unwrap();
    std::fs::write(root.join("specs/003-bad/verification.md"), "pass\n").unwrap();
    std::fs::write(
        root.join("specs/003-bad/acceptance.lock"),
        r#"{"tests":[],"retires":{}}"#,
    )
    .unwrap();

    let repo = repo_with_tooling(root);
    Lock {
        version: 1,
        spec: "001-a".into(),
        base: "a".repeat(40),
        runner: "@playwright/test 1.65.2".into(),
        harness: BTreeMap::new(),
        tests: vec![LockedTest {
            file: a_file.into(),
            scenario: "@AC-1".into(),
            sha256: a_sha.clone(),
        }],
        retires: vec![],
        support: BTreeMap::new(),
    }
    .write(&repo, &SpecDir::parse("001-a").unwrap())
    .unwrap();
    Lock {
        version: 1,
        spec: "002-b".into(),
        base: "a".repeat(40),
        runner: "@playwright/test 1.65.2".into(),
        harness: BTreeMap::new(),
        tests: vec![LockedTest {
            file: b_file.into(),
            scenario: "@AC-1".into(),
            sha256: b_sha,
        }],
        retires: vec![Retired {
            scenario: "001-a @AC-1".into(),
            file: a_file.into(),
            sha256: a_sha,
            replacement: Some(b_file.into()),
        }],
        support: BTreeMap::new(),
    }
    .write(&repo, &SpecDir::parse("002-b").unwrap())
    .unwrap();

    let suite = workspace_root().join("tests/acceptance/_harness/suite.ts");
    let output = Command::new("node")
        .arg("--input-type=module")
        .arg("-e")
        .arg("import { pathToFileURL } from 'node:url'; const m = await import(pathToFileURL(process.argv[1]).href); console.log(JSON.stringify(m.retiredCases(process.argv[2])));")
        .arg(&suite)
        .arg(root)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let retired: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let arr = retired.as_array().unwrap();
    assert_eq!(arr.len(), 1, "{retired}");
    assert_eq!(arr[0]["file"], "001-a/ac-1.spec.ts");
    assert_eq!(arr[0]["tag"], "@AC-1");
}
