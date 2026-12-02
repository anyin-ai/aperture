use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use crate::error::{Error, Result};
use crate::repo::{Repo, SpecDir};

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

static TITLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?m)^[ \t]*test(?:\.(?:only|skip|fixme|fail))?\(\s*(?:"((?:[^"\\]|\\.)*)"|'((?:[^'\\]|\\.)*)'|`((?:[^`\\]|\\.)*)`)"#,
    )
    .unwrap()
});
static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"@AC-\d+\b").unwrap());

pub fn files(repo: &Repo, spec: &SpecDir) -> Result<Vec<String>> {
    let mut found = Vec::new();
    let dir = repo.path(&spec.tests());
    if dir.is_dir() {
        walk(&repo.root, &dir, &mut found)?;
    }
    found.sort();
    Ok(found)
}

fn walk(root: &Path, dir: &Path, found: &mut Vec<String>) -> Result<()> {
    let entries = std::fs::read_dir(dir).map_err(|error| Error::io(dir, &error))?;
    for entry in entries {
        let entry = entry.map_err(|error| Error::io(dir, &error))?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if name != "fixtures" && name != "node_modules" {
                walk(root, &path, found)?;
            }
        } else if name.ends_with(".spec.ts") {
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
    let mut cases = Vec::new();
    for file in files(repo, spec)? {
        let text = crate::error::read(&repo.path(&file))?;
        cases.extend(parse(&file, &text));
    }
    Ok(cases)
}

pub fn parse(file: &str, text: &str) -> Vec<TestCase> {
    TITLE
        .captures_iter(text)
        .filter_map(|captures| {
            let whole = captures.get(0)?;
            let title = captures
                .get(1)
                .or_else(|| captures.get(2))
                .or_else(|| captures.get(3))?
                .as_str()
                .to_owned();
            let line = text[..whole.start()].matches('\n').count() + 1;
            let tags = TAG
                .find_iter(&title)
                .map(|tag| tag.as_str().to_owned())
                .collect();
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
}
