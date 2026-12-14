use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::markdown;
use crate::repo::{self, Repo, SpecDir};
use crate::typescript;

const BRIDGE: &str = include_str!("acceptance-cases.mjs");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestCase {
    pub file: String,
    pub title: String,
    pub line: usize,
    pub tags: Vec<String>,
}

impl TestCase {
    pub fn location(&self) -> String {
        format!("{}:{}", self.file, self.line)
    }
}

static CALL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?m)(?:^|[^A-Za-z0-9_$.])(?:\(\s*)*test(?:\s*\))*(?:\.(?:only|skip|fixme|fail))?(?:\s*\))*\(\s*["'`]"#,
    )
    .unwrap()
});

#[derive(Serialize)]
struct FileInput {
    file: String,
    text: String,
}

#[derive(Serialize)]
struct BridgeInput {
    files: Vec<FileInput>,
}

#[derive(Deserialize)]
struct BridgeOutput {
    cases: Vec<BridgeCase>,
}

#[derive(Deserialize)]
struct BridgeCase {
    file: String,
    title: String,
    line: usize,
    #[serde(default)]
    literal_chunks: Option<Vec<String>>,
}

pub fn files(repo: &Repo, spec: &SpecDir) -> Result<Vec<String>> {
    let mut found = Vec::new();
    let dir = repo.path(&spec.tests());
    if dir.is_dir() {
        walk(&repo.root, &dir, &mut found)?;
    }
    found.sort();
    Ok(found)
}

fn is_excluded_dir(name: &str) -> bool {
    matches!(name, "fixtures" | "node_modules")
}

fn is_spec_file(name: &str) -> bool {
    name.ends_with(".spec.ts")
}

fn is_eligible_path(file: &str) -> bool {
    if file.is_empty() || file.contains('\\') || !is_spec_file(file) {
        return false;
    }
    file.split('/').all(|component| {
        !component.is_empty()
            && component != "."
            && component != ".."
            && !is_excluded_dir(component)
    })
}

fn walk(root: &Path, dir: &Path, found: &mut Vec<String>) -> Result<()> {
    let entries = std::fs::read_dir(dir).map_err(|error| Error::io(dir, &error))?;
    for entry in entries {
        let entry = entry.map_err(|error| Error::io(dir, &error))?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if !is_excluded_dir(&name) {
                walk(root, &path, found)?;
            }
        } else if is_spec_file(&name) {
            found.push(relative(root, &path));
        }
    }
    Ok(())
}

pub fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

pub fn cases(repo: &Repo, spec: &SpecDir) -> Result<Vec<TestCase>> {
    let paths = files(repo, spec)?;
    cases_in_files(repo, &paths)
}

pub fn cases_in_files(repo: &Repo, files: &[String]) -> Result<Vec<TestCase>> {
    let mut inputs = Vec::with_capacity(files.len());
    for file in files {
        if !is_eligible_path(file) {
            continue;
        }
        let text = crate::error::read(&repo.path(file))?;
        inputs.push(FileInput {
            file: file.clone(),
            text,
        });
    }
    if inputs.is_empty() {
        return Ok(Vec::new());
    }
    parse_with_typescript(&repo.tooling, &inputs)
}

fn parse_with_typescript(tooling: &Path, inputs: &[FileInput]) -> Result<Vec<TestCase>> {
    let acceptance = tooling.join(repo::ACCEPTANCE);
    let payload = serde_json::to_vec(&BridgeInput {
        files: inputs
            .iter()
            .map(|entry| FileInput {
                file: entry.file.clone(),
                text: entry.text.clone(),
            })
            .collect(),
    })
    .map_err(|error| Error::new(format!("cannot encode test files: {error}")))?;
    let mut child = Command::new("node")
        .arg("--input-type=module")
        .arg("-e")
        .arg(BRIDGE)
        .arg(&acceptance)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| Error::new(format!("cannot run node to parse tests: {error}")))?;
    child
        .stdin
        .take()
        .ok_or_else(|| Error::new("cannot write to node"))?
        .write_all(&payload)
        .map_err(|error| Error::new(format!("cannot write to node: {error}")))?;
    let output = child
        .wait_with_output()
        .map_err(|error| Error::new(format!("node failed: {error}")))?;
    if !output.status.success() {
        return Err(Error::new(format!(
            "the TypeScript test parser failed; run `pnpm install --dir {}`: {}",
            acceptance.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    let parsed: BridgeOutput = serde_json::from_slice(&output.stdout)
        .map_err(|error| Error::new(format!("bad TypeScript test parser output: {error}")))?;
    Ok(parsed
        .cases
        .into_iter()
        .map(|case| {
            let tag_source = match &case.literal_chunks {
                Some(chunks) => chunks.join("x"),
                None => case.title.clone(),
            };
            let tags = markdown::ac_tags(&tag_source);
            TestCase {
                file: case.file,
                title: case.title,
                line: case.line,
                tags,
            }
        })
        .collect())
}

pub fn parse(file: &str, text: &str) -> Vec<TestCase> {
    let code = typescript::code(text);
    CALL.find_iter(&code.text)
        .filter_map(|call| {
            let title = text.get(code.literal(call.end() - 1)?)?.to_owned();
            let offset = call.as_str().find("test").unwrap_or(0);
            let line = text[..call.start() + offset].matches('\n').count() + 1;
            let tags = markdown::ac_tags(&title);
            Some(TestCase {
                file: file.to_owned(),
                title,
                line,
                tags,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_test_title_cites_its_tags() {
        let text = "import x;\n\ntest(\"@AC-3 a scenario\", async () => {\n  await test.step(\"Given @AC-9\", () => {});\n});\n";
        let cases = parse("tests/acceptance/001-good/ac-3.spec.ts", text);
        assert_eq!(cases.len(), 1);
        assert_eq!(cases[0].tags, ["@AC-3"]);
        assert_eq!(cases[0].line, 3);
    }

    #[test]
    fn single_quotes_templates_and_modifiers_are_titles_too() {
        let text = concat!(
            "test('@AC-1 one', () => {});\n",
            "test.",
            "only(`@AC-2 two`, () => {});\n",
            "test.describe(\"@AC-5 not a test\", () => {});\n"
        );
        let tags: Vec<_> = parse("f", text)
            .into_iter()
            .flat_map(|case| case.tags)
            .collect();
        assert_eq!(tags, ["@AC-1", "@AC-2"]);
    }

    #[test]
    fn a_test_call_inside_an_expression_is_not_a_test() {
        let text =
            "test(\"@AC-22 x\", () => {\n  const s = original.replace('test(\"@AC-1', 'x');\n});\n";
        let cases = parse("f", text);
        assert_eq!(cases.len(), 1);
        assert_eq!(cases[0].tags, ["@AC-22"]);
    }

    #[test]
    fn a_title_may_cite_two_tags_or_none() {
        let cases = parse(
            "f",
            "test(\"@AC-1 and @AC-2\", () => {});\ntest(\"plain\", () => {});\n",
        );
        assert_eq!(cases[0].tags.len(), 2);
        assert!(cases[1].tags.is_empty());
    }

    fn tags(text: &str) -> Vec<String> {
        parse("f", text)
            .into_iter()
            .flat_map(|case| case.tags)
            .collect()
    }

    #[test]
    fn a_block_commented_test_call_is_not_a_test() {
        let text = "/*\ntest(\"@AC-1 a scenario needs an executable test\", async () => {});\n*/\n";
        assert!(parse("f", text).is_empty());
    }

    #[test]
    fn a_line_commented_test_call_is_not_a_test() {
        let text = "// test(\"@AC-1 x\", async () => {});\n//\ttest('@AC-2 y', () => {});\n";
        assert!(parse("f", text).is_empty());
    }

    #[test]
    fn doc_comments_and_comments_after_code_hide_test_calls() {
        let text = concat!(
            "/**\n",
            " * test(\"@AC-1 in a doc comment\", () => {});\n",
            " */\n",
            "const x = 1; /* start\n",
            "test(\"@AC-2 in a comment opened after code\", () => {});\n",
            "end */\n",
            "const y = 2; // trailing\n",
        );
        assert!(parse("f", text).is_empty());
    }

    #[test]
    fn a_test_call_inside_a_multi_line_string_is_not_a_test() {
        let text = concat!(
            "const fixture = `\n",
            "test(\"@AC-1 inside a template\", () => {});\n",
            "`;\n",
            "const other = \"\\\n",
            "test('@AC-2 inside a continued string', () => {});\";\n",
        );
        assert!(parse("f", text).is_empty());
    }

    #[test]
    fn a_test_after_a_comment_keeps_its_line_and_title() {
        let text = concat!(
            "/* a \"quoted\" 'comment' with `ticks`\n",
            "   test(\"@AC-9 commented\", () => {}); */\n",
            "/* inline */ test(\"@AC-3 real // not a comment /* nor this\", () => {});\n",
            "test(// first argument follows\n",
            "  '@AC-4 also real', () => {});\n",
        );
        let cases = parse("f", text);
        assert_eq!(cases.len(), 2);
        assert_eq!(cases[0].title, "@AC-3 real // not a comment /* nor this");
        assert_eq!(cases[0].line, 3);
        assert_eq!(cases[1].tags, ["@AC-4"]);
        assert_eq!(cases[1].line, 4);
    }

    #[test]
    fn comment_markers_inside_strings_do_not_hide_the_next_test() {
        let text = concat!(
            "const url = \"http://localhost:8080/*\";\n",
            "const glob = 'specs/**/*.md';\n",
            "test(\"@AC-1 x\", () => {});\n",
            "const end = `*/ ${url} /*`;\n",
            "test(\"@AC-2 y\", () => {});\n",
        );
        assert_eq!(tags(text), ["@AC-1", "@AC-2"]);
    }

    #[test]
    fn regular_expression_literals_are_not_strings_or_comments() {
        let text = concat!(
            "const quote = /[\"'`]/g;\n",
            "const slashes = /\\/\\*[^/]*/;\n",
            "test(\"@AC-1 x\", () => {\n",
            "  expect(a / b / c).toBe(1); // \"\n",
            "});\n",
            "test(\"@AC-2 y\", () => {});\n",
        );
        assert_eq!(tags(text), ["@AC-1", "@AC-2"]);
    }

    #[test]
    fn a_template_title_with_an_expression_is_read_whole() {
        let text =
            "test(`@AC-1 ${name} /* not a comment */`, () => {});\ntest(\"@AC-2 y\", () => {});\n";
        let cases = parse("f", text);
        assert_eq!(cases[0].title, "@AC-1 ${name} /* not a comment */");
        assert_eq!(tags(text), ["@AC-1", "@AC-2"]);
    }

    #[test]
    fn an_unterminated_title_is_not_a_test() {
        assert!(parse("f", "test(\"@AC-1 x\n, () => {});\n").is_empty());
    }

    #[test]
    fn fixtures_are_not_tests_of_the_spec() {
        let dir = tempfile::tempdir().unwrap();
        let tests = dir.path().join("tests/acceptance/001-good");
        std::fs::create_dir_all(tests.join("fixtures/x")).unwrap();
        std::fs::write(tests.join("ac-1.spec.ts"), "").unwrap();
        std::fs::write(tests.join("helper.ts"), "").unwrap();
        std::fs::write(tests.join("fixtures/x/ac-1.spec.ts"), "").unwrap();
        let repo = Repo::new(dir.path().to_path_buf(), None);
        let spec = SpecDir::parse("001-good").unwrap();
        assert_eq!(
            files(&repo, &spec).unwrap(),
            ["tests/acceptance/001-good/ac-1.spec.ts"]
        );
    }

    #[test]
    fn cases_in_files_enforces_walk_eligibility_and_propagates_read_errors() {
        assert!(is_eligible_path("tests/acceptance/001-good/ac-1.spec.ts"));
        assert!(is_eligible_path(
            "tests/acceptance/001-good/nested/ac-1.spec.ts"
        ));
        assert!(is_eligible_path(
            "tests/acceptance/001-fixtures/ac-1.spec.ts"
        ));

        let ineligible = [
            "tests/acceptance/001-good/helper.ts",
            "tests/acceptance/001-good/fixtures/ac-1.spec.ts",
            "tests/acceptance/001-good/nested/node_modules/ac-1.spec.ts",
            "tests/acceptance/001-good/./ac-1.spec.ts",
            "tests/acceptance/001-good/../001-good/ac-1.spec.ts",
            "tests/acceptance/001-good//ac-1.spec.ts",
            "tests\\acceptance\\001-good\\ac-1.spec.ts",
            "/tests/acceptance/001-good/ac-1.spec.ts",
        ];
        for path in ineligible {
            assert!(!is_eligible_path(path), "expected ineligible: {path}");
        }

        let dir = tempfile::tempdir().unwrap();
        let repo = Repo::new(dir.path().to_path_buf(), None);
        let candidates: Vec<String> = ineligible.iter().map(|s| (*s).to_owned()).collect();
        assert!(cases_in_files(&repo, &candidates).unwrap().is_empty());

        let missing = vec!["tests/acceptance/001-good/missing.spec.ts".to_owned()];
        assert!(cases_in_files(&repo, &missing).is_err());
    }

    #[test]
    fn wrapped_test_registrations_and_crlf_continuations_are_handled() {
        let text = concat!(
            "void test(\"@AC-1 wrapped\", () => {});\r\n",
            "void (test)(\"@AC-4 parenthesized\", () => {});\r\n",
            "const other = \"\\\r\n",
            "test('@AC-2 inside crlf string', () => {});\";\r\n",
            "for (const row of [1, 2]) { (test(`@AC-3 row ${row}`, () => {})); }\r\n",
        );
        let cases = parse("f", text);
        assert_eq!(
            cases
                .iter()
                .map(|c| (c.line, c.tags.clone()))
                .collect::<Vec<_>>(),
            vec![
                (1, vec!["@AC-1".into()]),
                (2, vec!["@AC-4".into()]),
                (5, vec!["@AC-3".into()])
            ]
        );
    }

    #[test]
    fn cases_in_files_handles_empty_list_and_propagates_missing_file_error() {
        let dir = tempfile::tempdir().unwrap();
        let repo = Repo::new(dir.path().to_path_buf(), None);
        assert!(cases_in_files(&repo, &[]).unwrap().is_empty());
        assert!(
            cases_in_files(&repo, &["tests/acceptance/001-good/missing.spec.ts".into()]).is_err()
        );
    }
}
