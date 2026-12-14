use std::ffi::OsStr;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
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
    Ok(discover_files(repo, spec)?
        .into_iter()
        .map(|(report, _)| report)
        .collect())
}

fn discover_files(repo: &Repo, spec: &SpecDir) -> Result<Vec<(String, PathBuf)>> {
    let mut found = Vec::new();
    let rel_dir = spec.tests();
    if has_symlink_component(&repo.root, &rel_dir)? {
        return Ok(found);
    }
    let dir = repo.path(&rel_dir);
    match std::fs::symlink_metadata(&dir) {
        Ok(meta) if meta.file_type().is_dir() => {
            walk(&repo.root, &dir, &mut found)?;
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(Error::io(&dir, &error)),
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(found)
}

fn is_excluded_dir(name: &str) -> bool {
    matches!(name, "fixtures" | "node_modules")
}

fn is_spec_file(name: &str) -> bool {
    name.ends_with(".spec.ts")
}

fn is_spec_file_os(name: &OsStr) -> bool {
    name.as_encoded_bytes().ends_with(b".spec.ts")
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

fn has_symlink_component(root: &Path, rel: &str) -> Result<bool> {
    let mut current = root.to_path_buf();
    for component in rel.split('/') {
        if component.is_empty() {
            continue;
        }
        current.push(component);
        match std::fs::symlink_metadata(&current) {
            Ok(meta) if meta.file_type().is_symlink() => return Ok(true),
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(Error::io(&current, &error)),
        }
    }
    Ok(false)
}

fn report_path(root: &Path, path: &Path) -> Result<String> {
    let rel = path.strip_prefix(root).map_err(|_| {
        Error::new(format!(
            "test path '{}' is outside repository root '{}'",
            path.display(),
            root.display()
        ))
    })?;
    let mut parts = Vec::new();
    for component in rel.components() {
        let Component::Normal(os_part) = component else {
            return Err(Error::new(format!(
                "test path '{}' has an unsupported path component",
                path.display()
            )));
        };
        let Some(part) = os_part.to_str() else {
            return Err(Error::new(format!(
                "test path '{}' is not valid UTF-8",
                path.display()
            )));
        };
        if part.contains('\\') || part.contains('/') {
            return Err(Error::new(format!(
                "test path '{}' cannot be represented as a '/'-separated report path",
                path.display()
            )));
        }
        parts.push(part);
    }
    Ok(parts.join("/"))
}

fn walk(root: &Path, dir: &Path, found: &mut Vec<(String, PathBuf)>) -> Result<()> {
    let entries = std::fs::read_dir(dir).map_err(|error| Error::io(dir, &error))?;
    for entry in entries {
        let entry = entry.map_err(|error| Error::io(dir, &error))?;
        let path = entry.path();
        let file_type = entry
            .file_type()
            .map_err(|error| Error::io(&path, &error))?;
        if file_type.is_symlink() {
            continue;
        }
        let raw_name = entry.file_name();
        if file_type.is_dir() {
            if !raw_name.to_str().is_some_and(is_excluded_dir) {
                walk(root, &path, found)?;
            }
        } else if file_type.is_file() && is_spec_file_os(&raw_name) {
            let report = report_path(root, &path)?;
            found.push((report, path));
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
    let discovered = discover_files(repo, spec)?;
    let mut inputs = Vec::with_capacity(discovered.len());
    for (file, native_path) in discovered {
        let text = crate::error::read(&native_path)?;
        inputs.push(FileInput { file, text });
    }
    if inputs.is_empty() {
        return Ok(Vec::new());
    }
    parse_with_typescript(&repo.tooling, &inputs)
}

pub fn cases_in_files(repo: &Repo, files: &[String]) -> Result<Vec<TestCase>> {
    let mut inputs = Vec::with_capacity(files.len());
    for file in files {
        if !is_eligible_path(file) || has_symlink_component(&repo.root, file)? {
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

    #[cfg(unix)]
    #[test]
    fn walk_and_scoped_paths_skip_symlinks() {
        use std::os::unix::fs::symlink;

        let dir = tempfile::tempdir().unwrap();
        let tests = dir.path().join("tests/acceptance/001-good");
        let real = tests.join("real");
        std::fs::create_dir_all(&real).unwrap();
        std::fs::write(real.join("ac-1.spec.ts"), "").unwrap();
        symlink(&real, tests.join("alias")).unwrap();
        symlink(real.join("ac-1.spec.ts"), tests.join("link.spec.ts")).unwrap();
        symlink(&tests, dir.path().join("tests/acceptance/002-link")).unwrap();

        let repo = Repo::new(dir.path().to_path_buf(), None);
        let spec = SpecDir::parse("001-good").unwrap();
        assert_eq!(
            files(&repo, &spec).unwrap(),
            ["tests/acceptance/001-good/real/ac-1.spec.ts"]
        );

        let linked_spec = SpecDir::parse("002-link").unwrap();
        assert!(files(&repo, &linked_spec).unwrap().is_empty());

        let symlinked_inputs = vec![
            "tests/acceptance/001-good/alias/ac-1.spec.ts".to_owned(),
            "tests/acceptance/001-good/link.spec.ts".to_owned(),
        ];
        assert!(cases_in_files(&repo, &symlinked_inputs).unwrap().is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn files_and_cases_reject_backslash_in_native_filename() {
        let dir = tempfile::tempdir().unwrap();
        let tests = dir.path().join("tests/acceptance/001-good");
        std::fs::create_dir_all(&tests).unwrap();
        std::fs::write(tests.join("a\\b.spec.ts"), "").unwrap();

        let repo = Repo::new(dir.path().to_path_buf(), None);
        let spec = SpecDir::parse("001-good").unwrap();
        let err = files(&repo, &spec).unwrap_err().to_string();
        assert!(err.contains("a\\b.spec.ts"), "unexpected error: {err}");
        assert!(cases(&repo, &spec).is_err());
    }
}
