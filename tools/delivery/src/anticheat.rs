use std::collections::BTreeMap;

use regex::Regex;
use serde::Serialize;

use crate::error::{Error, Result};
use crate::git::{self, DiffLine};
use crate::repo::Repo;
use crate::rules::{AntiCheat, Globs, LineKind, ReviewRules, Scope};

pub const ANTI_CHEAT: &str = "anti-cheat";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Hit {
    pub path: String,
    pub line: usize,
    pub rule: String,
    pub message: String,
    pub removed: bool,
}

impl Hit {
    pub fn evidence(&self) -> String {
        let side = if self.removed { " (removed line)" } else { "" };
        format!(
            "{}:{}{side}: {} [{}]",
            self.path, self.line, self.message, self.rule
        )
    }
}

struct Compiled<'a> {
    rule: &'a crate::rules::AntiCheatRule,
    pattern: Regex,
    unless: Option<Regex>,
}

pub fn run(repo: &Repo, base: &str) -> Result<Vec<Hit>> {
    let rules = ReviewRules::load(&repo.tooling)?;
    scan(&rules.anti_cheat, &git::diff_lines(&repo.root, base)?)
}

pub fn scan(config: &AntiCheat, lines: &[DiffLine]) -> Result<Vec<Hit>> {
    let tests = Globs::new(&config.test_paths)?;
    let ignored = Globs::new(&config.ignore_paths)?;
    let compile = |pattern: &str| {
        Regex::new(pattern)
            .map_err(|error| Error::new(format!("bad anti-cheat pattern {pattern:?}: {error}")))
    };
    let rules: Vec<Compiled> = config
        .rules
        .iter()
        .map(|rule| {
            Ok(Compiled {
                rule,
                pattern: compile(&rule.pattern)?,
                unless: rule.unless.as_deref().map(compile).transpose()?,
            })
        })
        .collect::<Result<_>>()?;
    let relevant: Vec<&DiffLine> = lines
        .iter()
        .filter(|line| {
            let extension = line
                .path
                .rsplit_once('.')
                .map(|(_, ext)| ext)
                .unwrap_or_default();
            config.code_extensions.iter().any(|ext| ext == extension)
                && !ignored.matches(&line.path)
        })
        .collect();
    let mut hits = Vec::new();
    for compiled in &rules {
        let rule = compiled.rule;
        let in_scope = |line: &DiffLine| match rule.applies_to {
            Scope::Any => true,
            Scope::Test => tests.matches(&line.path),
            Scope::Product => !tests.matches(&line.path),
        };
        let matches = |line: &DiffLine| {
            compiled.pattern.is_match(&line.text)
                && !compiled
                    .unless
                    .as_ref()
                    .is_some_and(|unless| unless.is_match(&line.text))
        };
        let mut added_per_path: BTreeMap<&str, usize> = BTreeMap::new();
        let mut removed_per_path: BTreeMap<&str, usize> = BTreeMap::new();
        for line in relevant
            .iter()
            .filter(|line| in_scope(line) && matches(line))
        {
            let counts = if line.added {
                &mut added_per_path
            } else {
                &mut removed_per_path
            };
            *counts.entry(line.path.as_str()).or_default() += 1;
        }
        for line in relevant
            .iter()
            .filter(|line| in_scope(line) && matches(line))
        {
            let wanted = match rule.lines {
                LineKind::Added => line.added,
                LineKind::Removed => {
                    !line.added
                        && removed_per_path
                            .get(line.path.as_str())
                            .copied()
                            .unwrap_or(0)
                            > added_per_path.get(line.path.as_str()).copied().unwrap_or(0)
                }
            };
            if wanted {
                hits.push(Hit {
                    path: line.path.clone(),
                    line: line.line,
                    rule: rule.id.clone(),
                    message: rule.message.clone(),
                    removed: !line.added,
                });
            }
        }
    }
    hits.sort_by(|a, b| (&a.path, a.line).cmp(&(&b.path, b.line)));
    Ok(hits)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::AntiCheatRule;

    fn rule(
        id: &str,
        applies_to: Scope,
        lines: LineKind,
        pattern: &str,
        unless: Option<&str>,
    ) -> AntiCheatRule {
        AntiCheatRule {
            id: id.into(),
            applies_to,
            lines,
            pattern: pattern.into(),
            unless: unless.map(Into::into),
            message: id.replace('-', " "),
        }
    }

    fn config() -> AntiCheat {
        AntiCheat {
            code_extensions: vec!["ts".into(), "rs".into()],
            test_paths: vec!["tests/**".into(), "**/*.spec.ts".into()],
            ignore_paths: vec!["tests/acceptance/*/fixtures/**".into()],
            rules: vec![
                rule(
                    "skip-marker",
                    Scope::Any,
                    LineKind::Added,
                    r"\btest\.(skip|fixme|only)\(",
                    None,
                ),
                rule(
                    "test-detection",
                    Scope::Product,
                    LineKind::Added,
                    r"process\.env\.PLAYWRIGHT",
                    None,
                ),
                rule(
                    "weakened-assertion",
                    Scope::Test,
                    LineKind::Removed,
                    r"\bexpect\(",
                    None,
                ),
                rule(
                    "suppression-without-reason",
                    Scope::Any,
                    LineKind::Added,
                    concat!("eslint-", "disable"),
                    Some(concat!(
                        "eslint-",
                        r"disable(?:-next-line|-line)?\s+[@\w/-]+(?:\s*,\s*[@\w/-]+)*\s+--\s+\S"
                    )),
                ),
            ],
        }
    }

    fn line(path: &str, line: usize, text: &str, added: bool) -> DiffLine {
        DiffLine {
            path: path.into(),
            line,
            text: text.into(),
            added,
        }
    }

    #[test]
    fn an_added_skip_marker_is_named_with_file_and_line() {
        let marker = concat!("test.", "skip(\"@AC-1 x\", async () => {");
        let hits = scan(
            &config(),
            &[line(
                "tests/acceptance/001-good/ac-1.spec.ts",
                4,
                marker,
                true,
            )],
        )
        .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(
            hits[0].evidence(),
            "tests/acceptance/001-good/ac-1.spec.ts:4: skip marker [skip-marker]"
        );
    }

    #[test]
    fn a_removed_skip_marker_is_not_a_hit() {
        let marker = concat!("test.", "skip(\"x\", () => {});");
        let hits = scan(&config(), &[line("a.spec.ts", 1, marker, false)]).unwrap();
        assert!(hits.is_empty());
    }

    #[test]
    fn test_detection_counts_only_in_product_code() {
        let text = concat!("if (process.env.", "PLAYWRIGHT) return ok;");
        let hits = scan(
            &config(),
            &[
                line("apps/web/src/page.ts", 3, text, true),
                line("tests/x.spec.ts", 3, text, true),
            ],
        )
        .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, "apps/web/src/page.ts");
    }

    #[test]
    fn a_removed_assertion_without_a_replacement_is_weakening() {
        let lines = [
            line("tests/a.spec.ts", 5, "expect(a).toBe(1);", false),
            line("tests/a.spec.ts", 6, "expect(b).toBe(2);", false),
            line("tests/a.spec.ts", 5, "expect(a).toBe(1);", true),
        ];
        let hits = scan(&config(), &lines).unwrap();
        assert_eq!(hits.len(), 2);
        assert!(hits.iter().all(|hit| hit.removed));
    }

    #[test]
    fn a_moved_assertion_is_not_weakening() {
        let lines = [
            line("tests/a.spec.ts", 5, "expect(a).toBe(1);", false),
            line("tests/a.spec.ts", 9, "expect(a).toBe(1);", true),
        ];
        assert!(scan(&config(), &lines).unwrap().is_empty());
    }

    #[test]
    fn a_suppression_needs_a_rule_and_a_reason() {
        let bare = concat!("// eslint-", "disable-next-line");
        let reasoned = concat!(
            "// eslint-",
            "disable-next-line no-console -- the CLI prints to stdout"
        );
        let hits = scan(
            &config(),
            &[
                line("src/a.ts", 1, bare, true),
                line("src/b.ts", 1, reasoned, true),
            ],
        )
        .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, "src/a.ts");
    }

    #[test]
    fn fixture_paths_and_other_files_are_ignored() {
        let marker = concat!("test.", "only(\"x\", () => {});");
        let lines = [
            line(
                "tests/acceptance/001-x/fixtures/a/ac-1.spec.ts",
                1,
                marker,
                true,
            ),
            line("quality/review-rules.yaml", 1, marker, true),
        ];
        assert!(scan(&config(), &lines).unwrap().is_empty());
    }
}
