use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use aperture_delivery::acceptance;
use aperture_delivery::check::{self, Checker};
use aperture_delivery::lock::{self, Lock, LockedTest, Retired};
use aperture_delivery::repo::{Repo, SpecDir};
use aperture_delivery::spec::SpecDoc;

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
fn bridge_masks_shadowed_bindings_in_for_and_catch_scopes() {
    let dir = tempfile::tempdir().unwrap();
    let test_dir = dir.path().join("tests/acceptance/001-good");
    std::fs::create_dir_all(&test_dir).unwrap();
    let text = concat!(
        "const title = \"@AC-1\";\n",
        "const kept = \"@AC-9\";\n",
        "for (let title = \"@AC-2\", i = 0; i < 1; i++) {\n",
        "  test(title, async () => {});\n",
        "  test(kept, async () => {});\n",
        "}\n",
        "try {\n",
        "  throw new Error();\n",
        "} catch (title) {\n",
        "  test(title, async () => {});\n",
        "  test(kept, async () => {});\n",
        "}\n",
        "test(title, async () => {});\n",
    );
    std::fs::write(test_dir.join("scopes.spec.ts"), text).unwrap();

    let repo = repo_with_tooling(dir.path());
    let spec = SpecDir::parse("001-good").unwrap();
    let cases = acceptance::cases(&repo, &spec).unwrap();
    let tags: Vec<Vec<String>> = cases.into_iter().map(|case| case.tags).collect();
    assert_eq!(
        tags,
        vec![
            Vec::<String>::new(),
            vec!["@AC-9".to_owned()],
            Vec::<String>::new(),
            vec!["@AC-9".to_owned()],
            vec!["@AC-1".to_owned()],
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

    let spec_a_doc = SpecDoc::load(&repo, &SpecDir::parse("001-a").unwrap()).unwrap();
    let spec_b_doc = SpecDoc::load(&repo, &SpecDir::parse("002-b").unwrap()).unwrap();
    assert!(spec_a_doc.scenario("@AC-1").is_some());
    assert!(spec_b_doc.scenario("@AC-1").is_some());
    assert_eq!(spec_b_doc.supersedes.len(), 1);
    let sup = &spec_b_doc.supersedes[0];
    assert_eq!(sup.spec, "001-a");
    assert_eq!(sup.tag, "@AC-1");
    assert_eq!(sup.replaced_by.as_deref(), Some("@AC-1"));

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
    assert_eq!(arr[0]["file"], format!("{}/ac-1.spec.ts", sup.spec));
    assert_eq!(arr[0]["tag"], sup.tag);
    assert_eq!(
        arr[0]["terminalReplacement"]["tag"],
        sup.replaced_by.as_deref().unwrap()
    );
}

#[test]
fn bridge_keeps_unresolved_concatenation_boundaries() {
    let dir = tempfile::tempdir().unwrap();
    let test_dir = dir.path().join("tests/acceptance/001-good");
    std::fs::create_dir_all(&test_dir).unwrap();
    let text = concat!(
        "for (const suffix of [\"X\"]) {\n",
        "  test(\"@AC-\" + suffix + \"1\", async () => {});\n",
        "  test(suffix + \"@AC-2\", async () => {});\n",
        "  test(\"@AC-3\" + suffix, async () => {});\n",
        "  test(\"@AC-4 \" + suffix, async () => {});\n",
        "}\n",
        "for (const a of [\"X\"]) for (const b of [\"Y\"]) test(a + b, async () => {});\n",
    );
    std::fs::write(test_dir.join("concat.spec.ts"), text).unwrap();

    let repo = repo_with_tooling(dir.path());
    let spec = SpecDir::parse("001-good").unwrap();
    let cases = acceptance::cases(&repo, &spec).unwrap();
    let tags: Vec<Vec<String>> = cases.into_iter().map(|case| case.tags).collect();
    assert_eq!(
        tags,
        vec![
            Vec::<String>::new(),
            Vec::<String>::new(),
            Vec::<String>::new(),
            vec!["@AC-4".to_owned()],
            Vec::<String>::new(),
        ]
    );
}

#[test]
fn suite_ends_quoted_fences_and_ignores_multiline_html_comments() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for spec in ["001-a", "002-b", "003-c", "004-d", "005-e", "006-f"] {
        std::fs::create_dir_all(root.join(format!("specs/{spec}"))).unwrap();
        std::fs::create_dir_all(root.join(format!("tests/acceptance/{spec}"))).unwrap();
        std::fs::write(root.join(format!("specs/{spec}/verification.md")), "pass\n").unwrap();
    }

    let write_test = |spec: &str, body: &str| {
        let rel = format!("tests/acceptance/{spec}/ac-1.spec.ts");
        std::fs::write(root.join(&rel), body).unwrap();
        let sha = lock::sha256(&root.join(&rel)).unwrap();
        (rel, sha)
    };
    let (a_file, a_sha) = write_test("001-a", "test(\"@AC-1 a\", async () => {});\n");
    let (b_file, b_sha) = write_test("002-b", "test(\"@AC-1 b\", async () => {});\n");
    let (c_file, c_sha) = write_test("003-c", "test(\"@AC-1 c\", async () => {});\n");
    let (d_file, d_sha) = write_test("004-d", "test(\"@AC-1 d\", async () => {});\n");
    let (e_file, e_sha) = write_test("005-e", "test(\"@AC-1 e\", async () => {});\n");
    let (f_file, f_sha) = write_test("006-f", "test(\"@AC-1 f\", async () => {});\n");

    std::fs::write(
        root.join("specs/001-a/spec.md"),
        "# 001\n\n## Scenarios\n\n> ```gherkin\n@AC-1 @persona-developer\nScenario: old\n",
    )
    .unwrap();
    std::fs::write(
        root.join("specs/002-b/spec.md"),
        "# 002\n\n## Supersedes\n\n- `001-a @AC-1`. Replaced by `@AC-1`.\n\n## Scenarios\n\n```gherkin\n@AC-1 @persona-developer\nScenario: b\n```\n",
    )
    .unwrap();
    std::fs::write(
        root.join("specs/003-c/spec.md"),
        "# 003\n\n## Scenarios\n\n> ```gherkin\n> @AC-1 @persona-developer\n> Scenario: quoted\n> ```\n",
    )
    .unwrap();
    std::fs::write(
        root.join("specs/004-d/spec.md"),
        "# 004\n\n## Supersedes\n\n- `003-c @AC-1` <!--\n  replaced by `@AC-1`\n  -->\n\n## Scenarios\n\n```gherkin\n@AC-1 @persona-developer\nScenario: d\n```\n",
    )
    .unwrap();
    std::fs::write(
        root.join("specs/005-e/spec.md"),
        "# 005\n\n## Scenarios\n\n> ```gherkin\n> @AC-1 @persona-developer\n> Scenario: e\n> ```\n",
    )
    .unwrap();
    std::fs::write(
        root.join("specs/006-f/spec.md"),
        "# 006\n\n## Supersedes\n\n- `005-e @AC-1` <!--\n  hidden\n  --> replaced by `@AC-1`.\n\n## Scenarios\n\n```gherkin\n@AC-1 @persona-developer\nScenario: f\n```\n",
    )
    .unwrap();

    let repo = repo_with_tooling(root);
    let make_lock = |spec: &str, file: &str, sha: &str, retires: Vec<Retired>| {
        Lock {
            version: 1,
            spec: spec.into(),
            base: "a".repeat(40),
            runner: "@playwright/test 1.65.2".into(),
            harness: BTreeMap::new(),
            tests: vec![LockedTest {
                file: file.into(),
                scenario: "@AC-1".into(),
                sha256: sha.into(),
            }],
            retires,
            support: BTreeMap::new(),
        }
        .write(&repo, &SpecDir::parse(spec).unwrap())
        .unwrap();
    };
    make_lock("001-a", &a_file, &a_sha, vec![]);
    make_lock(
        "002-b",
        &b_file,
        &b_sha,
        vec![Retired {
            scenario: "001-a @AC-1".into(),
            file: a_file,
            sha256: a_sha,
            replacement: Some(b_file.clone()),
        }],
    );
    make_lock("003-c", &c_file, &c_sha, vec![]);
    make_lock(
        "004-d",
        &d_file,
        &d_sha,
        vec![Retired {
            scenario: "003-c @AC-1".into(),
            file: c_file,
            sha256: c_sha,
            replacement: Some(d_file.clone()),
        }],
    );
    make_lock("005-e", &e_file, &e_sha, vec![]);
    make_lock(
        "006-f",
        &f_file,
        &f_sha,
        vec![Retired {
            scenario: "005-e @AC-1".into(),
            file: e_file,
            sha256: e_sha,
            replacement: Some(f_file.clone()),
        }],
    );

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
    assert_eq!(arr[0]["file"], "005-e/ac-1.spec.ts");
    assert_eq!(arr[0]["tag"], "@AC-1");
}

#[test]
fn bridge_and_suite_resolve_const_and_concat_titles_with_shadowing() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for spec in ["001-old", "002-new"] {
        std::fs::create_dir_all(root.join(format!("specs/{spec}"))).unwrap();
        std::fs::create_dir_all(root.join(format!("tests/acceptance/{spec}"))).unwrap();
        std::fs::write(root.join(format!("specs/{spec}/verification.md")), "pass\n").unwrap();
    }

    let write_test = |rel: &str, body: &str| {
        std::fs::write(root.join(rel), body).unwrap();
        lock::sha256(&root.join(rel)).unwrap()
    };

    let f1 = "tests/acceptance/001-old/ac-1.spec.ts";
    let f2 = "tests/acceptance/001-old/ac-2.spec.ts";
    let f3 = "tests/acceptance/001-old/ac-3.spec.ts";
    let f4 = "tests/acceptance/001-old/ac-4.spec.ts";
    let f5 = "tests/acceptance/001-old/ac-5.spec.ts";
    let rep = "tests/acceptance/002-new/ac-1.spec.ts";

    let s1 = write_test(
        f1,
        "const title = \"@AC-1 const title\";\ntest(title, async () => {});\n",
    );
    let s2 = write_test(
        f2,
        "const tag = \"@AC-2\";\nconst suite = \"grp\";\ntest.describe(suite, () => {\n  test(tag + \" concat\", async () => {});\n});\n",
    );
    let s3 = write_test(
        f3,
        "let mutable = \"@AC-3 mutable\";\ntest(mutable, async () => {});\n",
    );
    let s4 = write_test(
        f4,
        "const title = \"@AC-4 outer\";\nfor (let title = \"@AC-4 loop\", i = 0; i < 1; i++) {\n  test(title, async () => {});\n}\n",
    );
    let s5 = write_test(
        f5,
        "let dyn = \"x\";\ntest(\"@AC-5\" + dyn, async () => {});\n",
    );
    let s_rep = write_test(
        rep,
        "const repTag = \"@AC-1\";\ntest(repTag + \" replacement\", async () => {});\n",
    );

    std::fs::write(
        root.join("specs/001-old/spec.md"),
        "# 001\n\n## Scenarios\n\n```gherkin\n@AC-1 @persona-developer\nScenario: one\n@AC-2 @persona-developer\nScenario: two\n@AC-3 @persona-developer\nScenario: three\n@AC-4 @persona-developer\nScenario: four\n@AC-5 @persona-developer\nScenario: five\n```\n",
    )
    .unwrap();
    std::fs::write(
        root.join("specs/002-new/spec.md"),
        concat!(
            "# 002\n\n## Supersedes\n\n",
            "- `001-old @AC-1`. Replaced by `@AC-1`.\n",
            "- `001-old @AC-2`. Replaced by `@AC-1`.\n",
            "- `001-old @AC-3`. Replaced by `@AC-1`.\n",
            "- `001-old @AC-4`. Replaced by `@AC-1`.\n",
            "- `001-old @AC-5`. Replaced by `@AC-1`.\n\n",
            "## Scenarios\n\n```gherkin\n@AC-1 @persona-developer\nScenario: rep\n```\n",
        ),
    )
    .unwrap();

    let repo = repo_with_tooling(root);
    Lock {
        version: 1,
        spec: "001-old".into(),
        base: "a".repeat(40),
        runner: "@playwright/test 1.65.2".into(),
        harness: BTreeMap::new(),
        tests: vec![
            LockedTest {
                file: f1.into(),
                scenario: "@AC-1".into(),
                sha256: s1.clone(),
            },
            LockedTest {
                file: f2.into(),
                scenario: "@AC-2".into(),
                sha256: s2.clone(),
            },
            LockedTest {
                file: f3.into(),
                scenario: "@AC-3".into(),
                sha256: s3.clone(),
            },
            LockedTest {
                file: f4.into(),
                scenario: "@AC-4".into(),
                sha256: s4.clone(),
            },
            LockedTest {
                file: f5.into(),
                scenario: "@AC-5".into(),
                sha256: s5.clone(),
            },
        ],
        retires: vec![],
        support: BTreeMap::new(),
    }
    .write(&repo, &SpecDir::parse("001-old").unwrap())
    .unwrap();

    Lock {
        version: 1,
        spec: "002-new".into(),
        base: "a".repeat(40),
        runner: "@playwright/test 1.65.2".into(),
        harness: BTreeMap::new(),
        tests: vec![LockedTest {
            file: rep.into(),
            scenario: "@AC-1".into(),
            sha256: s_rep,
        }],
        retires: vec![
            Retired {
                scenario: "001-old @AC-1".into(),
                file: f1.into(),
                sha256: s1,
                replacement: Some(rep.into()),
            },
            Retired {
                scenario: "001-old @AC-2".into(),
                file: f2.into(),
                sha256: s2,
                replacement: Some(rep.into()),
            },
            Retired {
                scenario: "001-old @AC-3".into(),
                file: f3.into(),
                sha256: s3,
                replacement: Some(rep.into()),
            },
            Retired {
                scenario: "001-old @AC-4".into(),
                file: f4.into(),
                sha256: s4,
                replacement: Some(rep.into()),
            },
            Retired {
                scenario: "001-old @AC-5".into(),
                file: f5.into(),
                sha256: s5,
                replacement: Some(rep.into()),
            },
        ],
        support: BTreeMap::new(),
    }
    .write(&repo, &SpecDir::parse("002-new").unwrap())
    .unwrap();

    let old_cases = acceptance::cases(&repo, &SpecDir::parse("001-old").unwrap()).unwrap();
    let old_tags: Vec<(&str, Vec<&str>)> = old_cases
        .iter()
        .map(|case| {
            (
                case.file.as_str(),
                case.tags.iter().map(String::as_str).collect(),
            )
        })
        .collect();
    assert_eq!(
        old_tags,
        vec![
            (f1, vec!["@AC-1"]),
            (f2, vec!["@AC-2"]),
            (f3, vec![]),
            (f4, vec![]),
            (f5, vec![]),
        ]
    );
    let new_cases = acceptance::cases(&repo, &SpecDir::parse("002-new").unwrap()).unwrap();
    assert_eq!(new_cases.len(), 1);
    assert_eq!(new_cases[0].tags, vec!["@AC-1"]);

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
    assert_eq!(arr.len(), 2, "{retired}");
    assert_eq!(arr[0]["file"], "001-old/ac-1.spec.ts");
    assert_eq!(arr[0]["tag"], "@AC-1");
    assert_eq!(
        arr[0]["titlePathChunks"],
        serde_json::json!([["@AC-1 const title"]])
    );
    assert_eq!(arr[1]["file"], "001-old/ac-2.spec.ts");
    assert_eq!(arr[1]["tag"], "@AC-2");
    assert_eq!(
        arr[1]["titlePathChunks"],
        serde_json::json!([["grp"], ["@AC-2 concat"]])
    );
}

#[test]
fn red_reporter_honors_loop_shadowing_of_outer_when_result() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let spec_file = root.join("loop-shadow.spec.ts");
    let report_file = root.join("red-report.json");
    let source = concat!(
        "test(\"@AC-1 shadowed for-of\", async () => {\n",
        "  const result = await when(\"run\", async () => ({ code: 0 }));\n",
        "  for (const result of [{ code: 1 }]) {\n",
        "    expect(result.code === 0).toBe(true);\n",
        "  }\n",
        "});\n",
        "test(\"@AC-2 shadowed for-init\", async () => {\n",
        "  const result = await when(\"run\", async () => ({ code: 0 }));\n",
        "  for (let result = 1; result < 2; result += 1) {\n",
        "    expect(result === 0).toBe(true);\n",
        "  }\n",
        "});\n",
        "test(\"@AC-3 unshadowed in loop\", async () => {\n",
        "  const result = await when(\"run\", async () => ({ code: 0 }));\n",
        "  for (const item of [{ code: 1 }]) {\n",
        "    expect(result.code === item.code).toBe(true);\n",
        "  }\n",
        "});\n",
    );
    std::fs::write(&spec_file, source).unwrap();

    let reporter = workspace_root().join("tools/delivery/src/red-reporter.mjs");
    let script = concat!(
        "import { pathToFileURL } from 'node:url';\n",
        "const { default: RedReporter } = await import(pathToFileURL(process.argv[1]).href);\n",
        "const specFile = process.argv[2];\n",
        "const outFile = process.argv[3];\n",
        "const rootDir = process.argv[4];\n",
        "process.env.APERTURE_RED_REPORT = outFile;\n",
        "const reporter = new RedReporter();\n",
        "reporter.onBegin({ rootDir });\n",
        "const cases = [\n",
        "  { id: '1', title: '@AC-1 shadowed for-of', testLine: 1, expectLine: 4, expectCol: 5 },\n",
        "  { id: '2', title: '@AC-2 shadowed for-init', testLine: 7, expectLine: 10, expectCol: 5 },\n",
        "  { id: '3', title: '@AC-3 unshadowed in loop', testLine: 13, expectLine: 16, expectCol: 5 },\n",
        "];\n",
        "for (const c of cases) {\n",
        "  const test = { id: c.id, title: c.title, location: { file: specFile, line: c.testLine } };\n",
        "  reporter.onTestBegin(test);\n",
        "  reporter.onTestEnd(test, {\n",
        "    status: 'failed',\n",
        "    errors: [],\n",
        "    steps: [{\n",
        "      title: 'Then',\n",
        "      error: null,\n",
        "      steps: [{\n",
        "        category: 'expect',\n",
        "        title: 'expect(received).toBe(expected)',\n",
        "        location: { file: specFile, line: c.expectLine, column: c.expectCol },\n",
        "        error: { message: 'expected true', stack: '' },\n",
        "        steps: [],\n",
        "      }],\n",
        "    }],\n",
        "  });\n",
        "}\n",
        "reporter.onEnd({ status: 'failed' });\n",
    );
    let output = Command::new("node")
        .current_dir(workspace_root())
        .arg("--input-type=module")
        .arg("-e")
        .arg(script)
        .arg(&reporter)
        .arg(&spec_file)
        .arg(&report_file)
        .arg(root)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let report: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&report_file).unwrap()).unwrap();
    let specs = report["suites"][0]["specs"].as_array().unwrap();
    assert_eq!(specs.len(), 3, "{report}");
    let observed: Vec<bool> = specs
        .iter()
        .map(|spec| {
            spec["tests"][0]["results"][0]["steps"][0]["expectSteps"][0]["observesNearestWhen"]
                .as_bool()
                .unwrap()
        })
        .collect();
    assert_eq!(observed, vec![false, false, true]);
}

#[test]
fn red_reporter_traces_safe_derived_aliases_only() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let spec_file = root.join("derived-alias.spec.ts");
    let report_file = root.join("red-report.json");
    let source = concat!(
        "test(\"@AC-1 derived trim alias\", async () => {\n",
        "  const result = await when(\"run\", async () => ({ stdout: \" ok \" }));\n",
        "  const output = result.stdout.trim();\n",
        "  expect(output).toBe(\"ok\");\n",
        "});\n",
        "test(\"@AC-2 unrelated method alias\", async () => {\n",
        "  const result = await when(\"run\", async () => ({ unrelated: () => \"ok\" }));\n",
        "  const output = result.unrelated();\n",
        "  expect(output).toBe(\"ok\");\n",
        "});\n",
        "test(\"@AC-3 constant slice alias\", async () => {\n",
        "  const result = await when(\"run\", async () => ({ stdout: \" ok \" }));\n",
        "  const output = result.stdout.slice(0, 0);\n",
        "  expect(output).toBe(\"ok\");\n",
        "});\n",
        "test(\"@AC-4 constant split alias\", async () => {\n",
        "  const result = await when(\"run\", async () => ({ stdout: \" ok \" }));\n",
        "  const output = result.stdout.split(\"\", 0);\n",
        "  expect(output).toBe(\"ok\");\n",
        "});\n",
    );
    std::fs::write(&spec_file, source).unwrap();

    let reporter = workspace_root().join("tools/delivery/src/red-reporter.mjs");
    let script = concat!(
        "import { pathToFileURL } from 'node:url';\n",
        "const { default: RedReporter } = await import(pathToFileURL(process.argv[1]).href);\n",
        "const specFile = process.argv[2];\n",
        "const outFile = process.argv[3];\n",
        "const rootDir = process.argv[4];\n",
        "process.env.APERTURE_RED_REPORT = outFile;\n",
        "const reporter = new RedReporter();\n",
        "reporter.onBegin({ rootDir });\n",
        "const cases = [\n",
        "  { id: '1', title: '@AC-1 derived trim alias', testLine: 1, expectLine: 4, expectCol: 3 },\n",
        "  { id: '2', title: '@AC-2 unrelated method alias', testLine: 6, expectLine: 9, expectCol: 3 },\n",
        "  { id: '3', title: '@AC-3 constant slice alias', testLine: 11, expectLine: 14, expectCol: 3 },\n",
        "  { id: '4', title: '@AC-4 constant split alias', testLine: 16, expectLine: 19, expectCol: 3 },\n",
        "];\n",
        "for (const c of cases) {\n",
        "  const test = { id: c.id, title: c.title, location: { file: specFile, line: c.testLine } };\n",
        "  reporter.onTestBegin(test);\n",
        "  reporter.onTestEnd(test, {\n",
        "    status: 'failed',\n",
        "    errors: [],\n",
        "    steps: [{\n",
        "      title: 'Then',\n",
        "      error: null,\n",
        "      steps: [{\n",
        "        category: 'expect',\n",
        "        title: 'expect(received).toBe(expected)',\n",
        "        location: { file: specFile, line: c.expectLine, column: c.expectCol },\n",
        "        error: { message: 'expected ok', stack: '' },\n",
        "        steps: [],\n",
        "      }],\n",
        "    }],\n",
        "  });\n",
        "}\n",
        "reporter.onEnd({ status: 'failed' });\n",
    );
    let output = Command::new("node")
        .current_dir(workspace_root())
        .arg("--input-type=module")
        .arg("-e")
        .arg(script)
        .arg(&reporter)
        .arg(&spec_file)
        .arg(&report_file)
        .arg(root)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let report: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&report_file).unwrap()).unwrap();
    let specs = report["suites"][0]["specs"].as_array().unwrap();
    assert_eq!(specs.len(), 4, "{report}");
    let observed: Vec<bool> = specs
        .iter()
        .map(|spec| {
            spec["tests"][0]["results"][0]["steps"][0]["expectSteps"][0]["observesNearestWhen"]
                .as_bool()
                .unwrap()
        })
        .collect();
    assert_eq!(observed, vec![true, false, false, false]);
}

#[test]
fn red_reporter_traces_to_string_with_safe_literal_radix_only() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let spec_file = root.join("to-string-radix.spec.ts");
    let report_file = root.join("red-report.json");
    let source = concat!(
        "test(\"@AC-1 valid literal radix\", async () => {\n",
        "  const result = await when(\"run\", async () => ({ status: 0 }));\n",
        "  const rendered = result.status?.toString(10);\n",
        "  expect(rendered).toBe(\"0\");\n",
        "});\n",
        "test(\"@AC-2 out of range radix\", async () => {\n",
        "  const result = await when(\"run\", async () => ({ status: 0 }));\n",
        "  const rendered = result.status?.toString(37);\n",
        "  expect(rendered).toBe(\"0\");\n",
        "});\n",
        "test(\"@AC-3 non-literal radix\", async () => {\n",
        "  const result = await when(\"run\", async () => ({ status: 0 }));\n",
        "  const base = 10;\n",
        "  const rendered = result.status?.toString(base);\n",
        "  expect(rendered).toBe(\"0\");\n",
        "});\n",
        "test(\"@AC-4 non-toString accessor with argument\", async () => {\n",
        "  const result = await when(\"run\", async () => ({ stdout: \" ok \" }));\n",
        "  const output = result.stdout.trim(10);\n",
        "  expect(output).toBe(\"ok\");\n",
        "});\n",
    );
    std::fs::write(&spec_file, source).unwrap();

    let reporter = workspace_root().join("tools/delivery/src/red-reporter.mjs");
    let script = concat!(
        "import { pathToFileURL } from 'node:url';\n",
        "const { default: RedReporter } = await import(pathToFileURL(process.argv[1]).href);\n",
        "const specFile = process.argv[2];\n",
        "const outFile = process.argv[3];\n",
        "const rootDir = process.argv[4];\n",
        "process.env.APERTURE_RED_REPORT = outFile;\n",
        "const reporter = new RedReporter();\n",
        "reporter.onBegin({ rootDir });\n",
        "const cases = [\n",
        "  { id: '1', title: '@AC-1 valid literal radix', testLine: 1, expectLine: 4, expectCol: 3 },\n",
        "  { id: '2', title: '@AC-2 out of range radix', testLine: 6, expectLine: 9, expectCol: 3 },\n",
        "  { id: '3', title: '@AC-3 non-literal radix', testLine: 11, expectLine: 15, expectCol: 3 },\n",
        "  { id: '4', title: '@AC-4 non-toString accessor with argument', testLine: 17, expectLine: 20, expectCol: 3 },\n",
        "];\n",
        "for (const c of cases) {\n",
        "  const test = { id: c.id, title: c.title, location: { file: specFile, line: c.testLine } };\n",
        "  reporter.onTestBegin(test);\n",
        "  reporter.onTestEnd(test, {\n",
        "    status: 'failed',\n",
        "    errors: [],\n",
        "    steps: [{\n",
        "      title: 'Then',\n",
        "      error: null,\n",
        "      steps: [{\n",
        "        category: 'expect',\n",
        "        title: 'expect(received).toBe(expected)',\n",
        "        location: { file: specFile, line: c.expectLine, column: c.expectCol },\n",
        "        error: { message: 'expected 0', stack: '' },\n",
        "        steps: [],\n",
        "      }],\n",
        "    }],\n",
        "  });\n",
        "}\n",
        "reporter.onEnd({ status: 'failed' });\n",
    );
    let output = Command::new("node")
        .current_dir(workspace_root())
        .arg("--input-type=module")
        .arg("-e")
        .arg(script)
        .arg(&reporter)
        .arg(&spec_file)
        .arg(&report_file)
        .arg(root)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let report: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&report_file).unwrap()).unwrap();
    let specs = report["suites"][0]["specs"].as_array().unwrap();
    assert_eq!(specs.len(), 4, "{report}");
    let observed: Vec<bool> = specs
        .iter()
        .map(|spec| {
            spec["tests"][0]["results"][0]["steps"][0]["expectSteps"][0]["observesNearestWhen"]
                .as_bool()
                .unwrap()
        })
        .collect();
    assert_eq!(observed, vec![true, false, false, false]);
}

#[test]
fn red_reporter_prefers_executed_when_location_over_unexecuted_branch() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let spec_file = root.join("executed-when.spec.ts");
    let report_file = root.join("red-report.json");
    let source = concat!(
        "test(\"@AC-1 executed when before unexecuted branch\", async () => {\n",
        "  const result = await when(\"planned\", async () => ({ output: \"old\" }));\n",
        "  if (false) {\n",
        "    await when(\"unused\", async () => ({ output: \"other\" }));\n",
        "  }\n",
        "  await then(\"the output contains new\", () => {\n",
        "    expect(result.output).toContain(\"new\");\n",
        "  });\n",
        "});\n",
        "test(\"@AC-2 earlier when after later executed when\", async () => {\n",
        "  const first = await when(\"first\", async () => ({ output: \"old\" }));\n",
        "  await when(\"second\", async () => ({ output: \"other\" }));\n",
        "  await then(\"the output contains new\", () => {\n",
        "    expect(first.output).toContain(\"new\");\n",
        "  });\n",
        "});\n",
        "test(\"@AC-3 when inside unrelated helper\", async () => {\n",
        "  async function helper() {\n",
        "    return await when(\"helper\", async () => ({ output: \"old\" }));\n",
        "  }\n",
        "  const result = await helper();\n",
        "  await then(\"the output contains new\", () => {\n",
        "    expect(result.output).toContain(\"new\");\n",
        "  });\n",
        "});\n",
    );
    std::fs::write(&spec_file, source).unwrap();

    let reporter = workspace_root().join("tools/delivery/src/red-reporter.mjs");
    let script = concat!(
        "import { pathToFileURL } from 'node:url';\n",
        "const { default: RedReporter } = await import(pathToFileURL(process.argv[1]).href);\n",
        "const specFile = process.argv[2];\n",
        "const outFile = process.argv[3];\n",
        "const rootDir = process.argv[4];\n",
        "process.env.APERTURE_RED_REPORT = outFile;\n",
        "const reporter = new RedReporter();\n",
        "reporter.onBegin({ rootDir });\n",
        "const cases = [\n",
        "  { id: '1', title: '@AC-1 executed when before unexecuted branch', testLine: 1, whenTitle: 'When planned', whenLine: 2, whenCol: 18, expectLine: 7, expectCol: 5 },\n",
        "  { id: '2', title: '@AC-2 earlier when after later executed when', testLine: 10, whenTitle: 'When second', whenLine: 12, whenCol: 3, expectLine: 14, expectCol: 5 },\n",
        "  { id: '3', title: '@AC-3 when inside unrelated helper', testLine: 17, whenTitle: 'When helper', whenLine: 19, whenCol: 12, expectLine: 23, expectCol: 5 },\n",
        "];\n",
        "for (const c of cases) {\n",
        "  const test = { id: c.id, title: c.title, location: { file: specFile, line: c.testLine } };\n",
        "  reporter.onTestBegin(test);\n",
        "  reporter.onTestEnd(test, {\n",
        "    status: 'failed',\n",
        "    errors: [],\n",
        "    steps: [\n",
        "      {\n",
        "        title: c.whenTitle,\n",
        "        location: { file: specFile, line: c.whenLine, column: c.whenCol },\n",
        "        error: null,\n",
        "        steps: [],\n",
        "      },\n",
        "      {\n",
        "        title: 'Then the output contains new',\n",
        "        error: null,\n",
        "        steps: [{\n",
        "          category: 'expect',\n",
        "          title: 'expect(received).toContain(expected)',\n",
        "          location: { file: specFile, line: c.expectLine, column: c.expectCol },\n",
        "          error: { message: 'expected new', stack: '' },\n",
        "          steps: [],\n",
        "        }],\n",
        "      },\n",
        "    ],\n",
        "  });\n",
        "}\n",
        "reporter.onEnd({ status: 'failed' });\n",
    );
    let output = Command::new("node")
        .current_dir(workspace_root())
        .arg("--input-type=module")
        .arg("-e")
        .arg(script)
        .arg(&reporter)
        .arg(&spec_file)
        .arg(&report_file)
        .arg(root)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let report: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&report_file).unwrap()).unwrap();
    let specs = report["suites"][0]["specs"].as_array().unwrap();
    assert_eq!(specs.len(), 3, "{report}");
    let observed: Vec<bool> = specs
        .iter()
        .map(|spec| {
            spec["tests"][0]["results"][0]["steps"][1]["expectSteps"][0]["observesNearestWhen"]
                .as_bool()
                .unwrap()
        })
        .collect();
    assert_eq!(observed, vec![true, false, false]);
}

#[test]
fn red_reporter_traces_slice_with_safe_positive_literal_ranges_only() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let spec_file = root.join("slice-range.spec.ts");
    let report_file = root.join("red-report.json");
    let source = concat!(
        "test(\"@AC-1 positive literal slice range\", async () => {\n",
        "  const result = await when(\"run\", async () => ({ stdout: \"hello world!\" }));\n",
        "  const prefix = result.stdout.slice(0, 12);\n",
        "  expect(prefix).toBe(\"hello\");\n",
        "});\n",
        "test(\"@AC-2 single non-negative literal slice\", async () => {\n",
        "  const result = await when(\"run\", async () => ({ stdout: \"hello world!\" }));\n",
        "  const tail = result.stdout.slice(4);\n",
        "  expect(tail).toBe(\"world\");\n",
        "});\n",
        "test(\"@AC-3 empty literal slice range\", async () => {\n",
        "  const result = await when(\"run\", async () => ({ stdout: \"hello world!\" }));\n",
        "  const empty = result.stdout.slice(0, 0);\n",
        "  expect(empty).toBe(\"hello\");\n",
        "});\n",
        "test(\"@AC-4 reversed literal slice range\", async () => {\n",
        "  const result = await when(\"run\", async () => ({ stdout: \"hello world!\" }));\n",
        "  const reversed = result.stdout.slice(12, 4);\n",
        "  expect(reversed).toBe(\"hello\");\n",
        "});\n",
        "test(\"@AC-5 negative literal slice range\", async () => {\n",
        "  const result = await when(\"run\", async () => ({ stdout: \"hello world!\" }));\n",
        "  const negative = result.stdout.slice(0, -1);\n",
        "  expect(negative).toBe(\"hello\");\n",
        "});\n",
        "test(\"@AC-6 non-literal slice bound\", async () => {\n",
        "  const result = await when(\"run\", async () => ({ stdout: \"hello world!\" }));\n",
        "  const end = 12;\n",
        "  const prefix = result.stdout.slice(0, end);\n",
        "  expect(prefix).toBe(\"hello\");\n",
        "});\n",
        "test(\"@AC-7 single negative literal slice\", async () => {\n",
        "  const result = await when(\"run\", async () => ({ stdout: \"hello world!\" }));\n",
        "  const last = result.stdout.slice(-1);\n",
        "  expect(last).toBe(\"!\");\n",
        "});\n",
        "test(\"@AC-8 chained slice calls\", async () => {\n",
        "  const result = await when(\"run\", async () => ({ stdout: \"hello world!\" }));\n",
        "  const empty = result.stdout.slice(0, 1).slice(1);\n",
        "  expect(empty).toBe(\"h\");\n",
        "});\n",
        "test(\"@AC-9 chained slice across aliases\", async () => {\n",
        "  const result = await when(\"run\", async () => ({ stdout: \"hello world!\" }));\n",
        "  const first = result.stdout.slice(0, 1);\n",
        "  const empty = first.slice(1);\n",
        "  expect(empty).toBe(\"h\");\n",
        "});\n",
    );
    std::fs::write(&spec_file, source).unwrap();

    let reporter = workspace_root().join("tools/delivery/src/red-reporter.mjs");
    let script = concat!(
        "import { pathToFileURL } from 'node:url';\n",
        "const { default: RedReporter } = await import(pathToFileURL(process.argv[1]).href);\n",
        "const specFile = process.argv[2];\n",
        "const outFile = process.argv[3];\n",
        "const rootDir = process.argv[4];\n",
        "process.env.APERTURE_RED_REPORT = outFile;\n",
        "const reporter = new RedReporter();\n",
        "reporter.onBegin({ rootDir });\n",
        "const cases = [\n",
        "  { id: '1', title: '@AC-1 positive literal slice range', testLine: 1, expectLine: 4, expectCol: 3 },\n",
        "  { id: '2', title: '@AC-2 single non-negative literal slice', testLine: 6, expectLine: 9, expectCol: 3 },\n",
        "  { id: '3', title: '@AC-3 empty literal slice range', testLine: 11, expectLine: 14, expectCol: 3 },\n",
        "  { id: '4', title: '@AC-4 reversed literal slice range', testLine: 16, expectLine: 19, expectCol: 3 },\n",
        "  { id: '5', title: '@AC-5 negative literal slice range', testLine: 21, expectLine: 24, expectCol: 3 },\n",
        "  { id: '6', title: '@AC-6 non-literal slice bound', testLine: 26, expectLine: 30, expectCol: 3 },\n",
        "  { id: '7', title: '@AC-7 single negative literal slice', testLine: 32, expectLine: 35, expectCol: 3 },\n",
        "  { id: '8', title: '@AC-8 chained slice calls', testLine: 37, expectLine: 40, expectCol: 3 },\n",
        "  { id: '9', title: '@AC-9 chained slice across aliases', testLine: 42, expectLine: 46, expectCol: 3 },\n",
        "];\n",
        "for (const c of cases) {\n",
        "  const test = { id: c.id, title: c.title, location: { file: specFile, line: c.testLine } };\n",
        "  reporter.onTestBegin(test);\n",
        "  reporter.onTestEnd(test, {\n",
        "    status: 'failed',\n",
        "    errors: [],\n",
        "    steps: [{\n",
        "      title: 'Then',\n",
        "      error: null,\n",
        "      steps: [{\n",
        "        category: 'expect',\n",
        "        title: 'expect(received).toBe(expected)',\n",
        "        location: { file: specFile, line: c.expectLine, column: c.expectCol },\n",
        "        error: { message: 'expected hello', stack: '' },\n",
        "        steps: [],\n",
        "      }],\n",
        "    }],\n",
        "  });\n",
        "}\n",
        "reporter.onEnd({ status: 'failed' });\n",
    );
    let output = Command::new("node")
        .current_dir(workspace_root())
        .arg("--input-type=module")
        .arg("-e")
        .arg(script)
        .arg(&reporter)
        .arg(&spec_file)
        .arg(&report_file)
        .arg(root)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let report: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&report_file).unwrap()).unwrap();
    let specs = report["suites"][0]["specs"].as_array().unwrap();
    assert_eq!(specs.len(), 9, "{report}");
    let observed: Vec<bool> = specs
        .iter()
        .map(|spec| {
            spec["tests"][0]["results"][0]["steps"][0]["expectSteps"][0]["observesNearestWhen"]
                .as_bool()
                .unwrap()
        })
        .collect();
    assert_eq!(
        observed,
        vec![true, true, false, false, false, false, true, false, false]
    );
}
