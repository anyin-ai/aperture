use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use regex::Regex;
use serde_json::Value;

use crate::acceptance;
use crate::check::{self, Checker};
use crate::error::{Error, Result};
use crate::finding::Finding;
use crate::git;
use crate::lock::{self, Lock, LockedTest, Retired};
use crate::markdown;
use crate::repo::{self, IsolatedMetadata, Repo, SpecDir};
use crate::scenarios::outline_row_id;
use crate::spec::SpecDoc;

pub const RED: &str = "red-proof";
const REPORTER: &str = include_str!("red-reporter.mjs");

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Red,
    Passed,
    Skipped,
    NotAssertion { step: String, message: String },
    OutsideSteps { message: String },
    NeedsNothing { step: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub file: String,
    pub title: String,
    pub line: Option<usize>,
    pub file_sha256_begin: Option<String>,
    pub file_sha256_end: Option<String>,
    pub verdict: Verdict,
}

impl Outcome {
    pub fn finding(&self) -> Option<Finding> {
        let test = format!("{}: test {:?}", self.file, self.title);
        let message = match &self.verdict {
            Verdict::Red => return None,
            Verdict::Passed => {
                format!("{test} passes; a new test must fail until the spec is implemented")
            }
            Verdict::Skipped => format!("{test} is skipped; a new test must run and fail"),
            Verdict::NotAssertion { step, message } => {
                format!("{test} fails at step {step:?} with {message:?}, which is not an assertion")
            }
            Verdict::OutsideSteps { message } => format!(
                "{test} fails outside a Given, When or Then step with {message:?}; that is not an assertion"
            ),
            Verdict::NeedsNothing { step } => format!(
                "{test} first fails at step {step:?}, which needs nothing the plan lists under \"What enters\""
            ),
        };
        Some(Finding::new(RED, message).at(&self.file))
    }
}

static ANSI: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\x1b\[[0-9;]*m").unwrap());
static STACK_FRAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*at\s+(?:.*\()?[^()\s]+:\d+(?::\d+)?\)?$").unwrap());
static ASSERTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:Error: )?(?:Timed out \d+ms waiting for )?expect(?:\.[A-Za-z]+)?\(").unwrap()
});
static MATCHER_ERROR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^(?:matcher error:|(?:TypeError: )?expect\([^)]*\)\.[A-Za-z0-9_.]+\s+is not a function\b|(?:Error: )?(?:to[A-Za-z]+ can be only used with\b|`?expect(?:\.[A-Za-z]+)?\(\)`? accepts only\b))",
    )
    .unwrap()
});
const KEYWORDS: [&str; 5] = ["Given ", "When ", "Then ", "And ", "But "];

pub fn first_line(message: &str) -> String {
    ANSI.replace_all(message, "")
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or_default()
        .trim()
        .to_owned()
}

fn strip_custom_titles(message: &str, titles: &[&str]) -> String {
    let cleaned_message = ANSI.replace_all(message, "");
    let mut rest = cleaned_message.trim_start();
    if let Some(after) = rest.strip_prefix("Error:") {
        rest = after.trim_start();
    }
    for title in titles {
        let cleaned_title = ANSI.replace_all(title, "");
        let normalized_title = cleaned_title.trim_start();
        if normalized_title.is_empty() {
            continue;
        }
        while let Some(after) = rest.strip_prefix(normalized_title) {
            if !after.starts_with('\n') && !after.starts_with("\r\n") {
                break;
            }
            let after = after.trim_start();
            if after.is_empty() {
                break;
            }
            rest = after;
        }
    }
    rest.to_owned()
}

fn matcher_error_after_signature<'a>(lines: &[&'a str], signature: usize) -> Option<&'a str> {
    lines[signature + 1..]
        .iter()
        .copied()
        .find(|line| !line.is_empty() && !line.starts_with("Locator:"))
        .filter(|line| {
            let lower = line.to_ascii_lowercase();
            lower.starts_with("matcher error:") || lower.starts_with("error:")
        })
}

fn classify_expect_diagnostic(diagnostic: &str) -> std::result::Result<(), String> {
    let lines: Vec<&str> = diagnostic
        .lines()
        .take_while(|line| !STACK_FRAME.is_match(line))
        .map(str::trim)
        .collect();
    let Some(first_index) = lines.iter().position(|line| !line.is_empty()) else {
        return Err(String::new());
    };
    let first = lines[first_index];
    if !ASSERTION.is_match(first) || MATCHER_ERROR.is_match(first) {
        return Err(first.to_owned());
    }
    if let Some(error) = matcher_error_after_signature(&lines, first_index) {
        return Err(error.to_owned());
    }
    Ok(())
}

fn unquoted_signature(lines: &[&str]) -> Option<usize> {
    let mut signature = None;
    let mut in_received_quote = false;
    for (index, line) in lines.iter().enumerate() {
        if in_received_quote {
            if line.ends_with('"') {
                in_received_quote = false;
            }
            continue;
        }
        if (line.starts_with("Received:") || line.starts_with("Received "))
            && let Some((_, value)) = line.split_once(':')
        {
            let trimmed = value.trim();
            if trimmed.starts_with('"') && trimmed.bytes().filter(|&b| b == b'"').count() % 2 == 1 {
                in_received_quote = true;
                continue;
            }
        }
        if ASSERTION.is_match(line) && !MATCHER_ERROR.is_match(line) {
            signature = Some(index);
        }
    }
    signature
}

pub fn is_assertion(message: &str) -> bool {
    let cleaned = ANSI.replace_all(message, "");
    let lines: Vec<&str> = cleaned
        .lines()
        .take_while(|line| !STACK_FRAME.is_match(line))
        .map(str::trim)
        .collect();
    let Some(signature) = unquoted_signature(&lines) else {
        return false;
    };
    matcher_error_after_signature(&lines, signature).is_none()
}

fn error_summary(message: &str) -> String {
    let cleaned = ANSI.replace_all(message, "");
    let lines: Vec<&str> = cleaned
        .lines()
        .take_while(|line| !STACK_FRAME.is_match(line))
        .map(str::trim)
        .collect();
    unquoted_signature(&lines)
        .and_then(|signature| matcher_error_after_signature(&lines, signature))
        .map(str::to_owned)
        .unwrap_or_else(|| first_line(message))
}

pub fn evaluate(report: &Value, what_enters: &[String]) -> Vec<Outcome> {
    let mut outcomes = Vec::new();
    collect(report.get("suites"), what_enters, &mut outcomes);
    outcomes
}

fn collect(suites: Option<&Value>, what_enters: &[String], outcomes: &mut Vec<Outcome>) {
    for suite in suites.and_then(Value::as_array).into_iter().flatten() {
        for spec in suite
            .get("specs")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let file = format!(
                "{}/{}",
                repo::ACCEPTANCE,
                spec["file"].as_str().unwrap_or_default()
            );
            let title = spec["title"].as_str().unwrap_or_default().to_owned();
            let line = spec
                .get("line")
                .and_then(Value::as_u64)
                .and_then(|value| usize::try_from(value).ok());
            let file_sha256_begin = spec
                .get("fileSha256Begin")
                .and_then(Value::as_str)
                .map(str::to_owned);
            let file_sha256_end = spec
                .get("fileSha256End")
                .and_then(Value::as_str)
                .map(str::to_owned);
            for test in spec
                .get("tests")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let result = test
                    .get("results")
                    .and_then(Value::as_array)
                    .and_then(|results| results.last());
                outcomes.push(Outcome {
                    file: file.clone(),
                    title: title.clone(),
                    line,
                    file_sha256_begin: file_sha256_begin.clone(),
                    file_sha256_end: file_sha256_end.clone(),
                    verdict: result.map_or(Verdict::Skipped, |result| verdict(result, what_enters)),
                });
            }
        }
        collect(suite.get("suites"), what_enters, outcomes);
    }
}

fn error_matches(candidate: &Value, message: &str, stack: &str) -> bool {
    let cand_message = candidate["message"].as_str().unwrap_or_default();
    if cand_message != message {
        return false;
    }
    let cand_stack = candidate["stack"].as_str().unwrap_or_default();
    stack.is_empty() || cand_stack.is_empty() || cand_stack == stack
}

fn validate_expect_step(
    expect_step: &Value,
    fallback_message: &str,
) -> std::result::Result<(), String> {
    let expect_message = expect_step["message"].as_str().unwrap_or(fallback_message);
    let titles: Vec<&str> = expect_step
        .get("titles")
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(Value::as_str).collect())
        .unwrap_or_else(|| expect_step["title"].as_str().into_iter().collect());
    let diagnostic = strip_custom_titles(expect_message, &titles);
    classify_expect_diagnostic(&diagnostic).map_err(|problem| {
        if problem.is_empty() {
            first_line(fallback_message)
        } else {
            problem
        }
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StepPhase {
    Given,
    When,
    Then,
}

const OUTPUT_PREDICATES: &[&str] = &[
    "is", "was", "contains", "includes", "says", "shows", "prints", "mentions", "lists", "reports",
    "matches", "starts", "ends", "equals", "has", "does", "should", "must",
];

const COMMAND_PREDICATES: &[&str] = &[
    "exits", "succeeds", "fails", "returns", "prints", "outputs", "writes", "responds", "produces",
    "reports", "is", "was", "does", "should", "must",
];

const RESPONSE_PREDICATES: &[&str] = &[
    "is", "was", "has", "contains", "includes", "returns", "says", "shows", "matches", "equals",
    "does", "should", "must",
];

const STATUS_PREDICATES: &[&str] = &["is", "was", "equals", "matches", "does", "should", "must"];

const PRONOUN_PREDICATES: &[&str] = &[
    "prints", "exits", "outputs", "returns", "succeeds", "fails", "responds", "writes",
];

const WHEN_OUTCOME_RULES: [(&[&str], &[&str]); 11] = [
    (&["the", "output"], OUTPUT_PREDICATES),
    (&["the", "stdout"], OUTPUT_PREDICATES),
    (&["stdout"], OUTPUT_PREDICATES),
    (&["the", "stderr"], OUTPUT_PREDICATES),
    (&["stderr"], OUTPUT_PREDICATES),
    (&["the", "command"], COMMAND_PREDICATES),
    (&["the", "response"], RESPONSE_PREDICATES),
    (&["the", "exit", "code"], STATUS_PREDICATES),
    (&["the", "exit", "status"], STATUS_PREDICATES),
    (&["the", "status"], STATUS_PREDICATES),
    (&["it"], PRONOUN_PREDICATES),
];

fn step_mentions_enters(step: &Value, what_enters: &[String]) -> bool {
    let title = step["title"].as_str().unwrap_or_default();
    what_enters
        .iter()
        .any(|item| markdown::contains_exact(title, item))
}

fn step_phases(steps: &[&Value]) -> Vec<Option<StepPhase>> {
    let mut phases = Vec::with_capacity(steps.len());
    let mut current = None;
    for step in steps {
        let title = step["title"].as_str().unwrap_or_default();
        if title.starts_with("Given ") {
            current = Some(StepPhase::Given);
        } else if title.starts_with("When ") {
            current = Some(StepPhase::When);
        } else if title.starts_with("Then ") {
            current = Some(StepPhase::Then);
        }
        phases.push(current);
    }
    phases
}

fn asserts_when_outcome(title: &str) -> bool {
    let unquoted = markdown::without_quotes(title);
    let words: Vec<String> = unquoted
        .split_whitespace()
        .map(|word| {
            word.trim_matches(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_' && ch != '-')
                .to_ascii_lowercase()
        })
        .filter(|word| !word.is_empty())
        .collect();
    let rest = match words.first().map(String::as_str) {
        Some("then" | "and" | "but") => &words[1..],
        _ => &words[..],
    };
    WHEN_OUTCOME_RULES.iter().any(|(subject, predicates)| {
        let Some(predicate) = rest.get(subject.len()) else {
            return false;
        };
        rest.iter()
            .zip(subject.iter())
            .all(|(word, expected)| word == expected)
            && predicates.contains(&predicate.as_str())
    })
}

fn step_needs_planned(
    steps: &[&Value],
    failing_index: usize,
    what_enters: &[String],
    observes_nearest_when: Option<bool>,
) -> bool {
    let Some(failing_step) = steps.get(failing_index) else {
        return false;
    };
    let phases = step_phases(steps);
    if phases.get(failing_index).copied().flatten() != Some(StepPhase::Then) {
        return step_mentions_enters(failing_step, what_enters);
    }
    let observes = match observes_nearest_when {
        Some(value) => value,
        None => {
            let failing_title = failing_step["title"].as_str().unwrap_or_default();
            asserts_when_outcome(failing_title)
        }
    };
    if !observes {
        return false;
    }
    let mut seen_when = false;
    for index in (0..failing_index).rev() {
        match phases[index] {
            Some(StepPhase::Then) if !seen_when => continue,
            Some(StepPhase::When) => {
                seen_when = true;
                if step_mentions_enters(steps[index], what_enters) {
                    return true;
                }
                if steps[index]["title"]
                    .as_str()
                    .unwrap_or_default()
                    .starts_with("When ")
                {
                    break;
                }
            }
            _ => break,
        }
    }
    false
}

fn structured_verdict(result: &Value, steps: &[&Value], what_enters: &[String]) -> Verdict {
    let mut errors: Vec<(&str, &str)> = result
        .get("errors")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|error| {
            let message = error["message"].as_str()?;
            let stack = error["stack"].as_str().unwrap_or_default();
            Some((message, stack))
        })
        .collect();
    if errors.is_empty() {
        if let Some(step) = steps
            .iter()
            .find(|step| step.get("error").is_some_and(|error| !error.is_null()))
        {
            let message = step["error"]["message"].as_str().unwrap_or_default();
            let stack = step["error"]["stack"].as_str().unwrap_or_default();
            errors.push((message, stack));
        } else {
            return Verdict::OutsideSteps {
                message: format!("status {}", result["status"]),
            };
        }
    }
    for (message, stack) in errors {
        let mut matched: Vec<(usize, &Value, &Value)> = Vec::new();
        for (step_index, step) in steps.iter().enumerate() {
            for expect_step in step
                .get("expectSteps")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                if error_matches(expect_step, message, stack) {
                    matched.push((step_index, *step, expect_step));
                }
            }
        }
        if matched.is_empty() {
            if let Some(step) = steps.iter().find(|step| {
                step.get("error")
                    .is_some_and(|error| !error.is_null() && error_matches(error, message, stack))
            }) {
                return Verdict::NotAssertion {
                    step: step["title"].as_str().unwrap_or_default().to_owned(),
                    message: first_line(message),
                };
            }
            return Verdict::OutsideSteps {
                message: first_line(message),
            };
        }
        let mut earliest_step: Option<(usize, &str, Option<bool>)> = None;
        for (step_index, step, expect_step) in matched {
            let step_title = step["title"].as_str().unwrap_or_default();
            if let Err(problem) = validate_expect_step(expect_step, message) {
                return Verdict::NotAssertion {
                    step: step_title.to_owned(),
                    message: problem,
                };
            }
            let observes = expect_step
                .get("observesNearestWhen")
                .and_then(Value::as_bool);
            match earliest_step {
                None => earliest_step = Some((step_index, step_title, observes)),
                Some((best, _, _)) if step_index < best => {
                    earliest_step = Some((step_index, step_title, observes));
                }
                Some((best, title, prev)) if step_index == best => {
                    let combined = match (prev, observes) {
                        (Some(a), Some(b)) => Some(a && b),
                        (Some(a), None) | (None, Some(a)) => Some(a),
                        (None, None) => None,
                    };
                    earliest_step = Some((best, title, combined));
                }
                _ => {}
            }
        }
        let Some((failing_index, failing_title, observes_nearest_when)) = earliest_step else {
            return Verdict::OutsideSteps {
                message: first_line(message),
            };
        };
        if !step_needs_planned(steps, failing_index, what_enters, observes_nearest_when) {
            return Verdict::NeedsNothing {
                step: failing_title.to_owned(),
            };
        }
    }
    Verdict::Red
}

fn verdict(result: &Value, what_enters: &[String]) -> Verdict {
    match result["status"].as_str().unwrap_or_default() {
        "passed" => return Verdict::Passed,
        "skipped" => return Verdict::Skipped,
        _ => {}
    }
    let steps: Vec<&Value> = result
        .get("steps")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|step| {
            let title = step["title"].as_str().unwrap_or_default();
            KEYWORDS.iter().any(|keyword| title.starts_with(keyword))
        })
        .collect();
    if steps.iter().any(|step| step.get("expectSteps").is_some()) {
        return structured_verdict(result, &steps, what_enters);
    }
    let Some((failing, step)) = steps
        .iter()
        .enumerate()
        .find(|(_, step)| step.get("error").is_some_and(|error| !error.is_null()))
    else {
        let message = result
            .get("errors")
            .and_then(Value::as_array)
            .and_then(|errors| errors.first())
            .and_then(|error| error["message"].as_str())
            .map_or_else(|| format!("status {}", result["status"]), first_line);
        return Verdict::OutsideSteps { message };
    };
    let title = step["title"].as_str().unwrap_or_default().to_owned();
    let message = step["error"]["message"].as_str().unwrap_or_default();
    if !is_assertion(message) {
        return Verdict::NotAssertion {
            step: title,
            message: error_summary(message),
        };
    }
    if step_needs_planned(&steps, failing, what_enters, None) {
        Verdict::Red
    } else {
        Verdict::NeedsNothing { step: title }
    }
}

pub const LAUNCHER: &str = "aperture";

pub struct Product {
    root: PathBuf,
    parent: PathBuf,
    worktree: PathBuf,
}

impl Product {
    pub fn at(repo: &Repo, base: &str) -> Result<Self> {
        let temp = std::env::temp_dir();
        let pid = std::process::id();
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        let mut parent = None;
        for attempt in 0u32..1000 {
            let candidate = temp.join(format!("aperture-red-{pid}-{nanos}-{attempt}"));
            match std::fs::create_dir(&candidate) {
                Ok(()) => {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        std::fs::set_permissions(
                            &candidate,
                            std::fs::Permissions::from_mode(0o700),
                        )
                        .map_err(|error| Error::io(&candidate, &error))?;
                    }
                    parent = Some(candidate);
                    break;
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(Error::io(&candidate, &error)),
            }
        }
        let Some(parent) = parent else {
            return Err(Error::new(
                "cannot allocate private RED worktree parent directory",
            ));
        };
        let worktree = parent.join("worktree");
        let product = Self {
            root: repo.root.clone(),
            parent,
            worktree,
        };
        let path = product.worktree.to_string_lossy().into_owned();
        git::run(
            &product.root,
            &["worktree", "add", "--force", "--detach", &path, base],
        )?;
        Ok(product)
    }

    pub fn binary(&self) -> PathBuf {
        self.worktree.join(LAUNCHER)
    }

    pub fn worktree(&self) -> &Path {
        &self.worktree
    }

    pub fn description(&self, base: &str) -> String {
        if self.binary().is_file() {
            format!("the product is built from {base} by its ./{LAUNCHER}")
        } else {
            format!("{base} has no ./{LAUNCHER}, so the tests ran with no product")
        }
    }

    fn remove(&self) {
        if self.worktree.exists() {
            let path = self.worktree.to_string_lossy().into_owned();
            let _ = git::run(&self.root, &["worktree", "remove", "--force", &path]);
        }
        let _ = std::fs::remove_dir_all(&self.parent);
    }
}

impl Drop for Product {
    fn drop(&mut self) {
        self.remove();
    }
}

struct StagedAcceptance {
    root: PathBuf,
}

impl StagedAcceptance {
    fn create(repo: &Repo, spec: &SpecDir) -> Result<Self> {
        let base = std::env::temp_dir();
        let pid = std::process::id();
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        let mut root = None;
        for attempt in 0u32..1000 {
            let candidate = base.join(format!("aperture-red-exec-{pid}-{nanos}-{attempt}"));
            match std::fs::create_dir(&candidate) {
                Ok(()) => {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        std::fs::set_permissions(
                            &candidate,
                            std::fs::Permissions::from_mode(0o700),
                        )
                        .map_err(|error| Error::io(&candidate, &error))?;
                    }
                    root = Some(candidate);
                    break;
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(Error::io(&candidate, &error)),
            }
        }
        let Some(root) = root else {
            return Err(Error::new(
                "cannot allocate private RED execution staging directory",
            ));
        };
        let staged = Self { root };
        let staged_acceptance = staged.root.join(repo::ACCEPTANCE);
        std::fs::create_dir_all(&staged_acceptance)
            .map_err(|error| Error::io(&staged_acceptance, &error))?;
        copy_tree_readonly(&repo.path(repo::HARNESS), &staged.root.join(repo::HARNESS))?;
        copy_tree_readonly(&repo.path(&spec.tests()), &staged.root.join(spec.tests()))?;
        for rel in ["package.json", "tsconfig.json"] {
            let src = repo.path(repo::ACCEPTANCE).join(rel);
            if src.is_file() {
                copy_file_readonly(&src, &staged_acceptance.join(rel))?;
            }
        }
        let config_src = effective_playwright_config(repo);
        if config_src.is_file() {
            copy_file_readonly(&config_src, &staged_acceptance.join("playwright.config.ts"))?;
        }
        let nm_src = repo.path(repo::ACCEPTANCE).join("node_modules");
        if let Ok(real_nm) = std::fs::canonicalize(&nm_src) {
            #[cfg(unix)]
            std::os::unix::fs::symlink(&real_nm, staged_acceptance.join("node_modules"))
                .map_err(|error| Error::io(&staged_acceptance.join("node_modules"), &error))?;
        }
        for top in STAGED_VISIBLE_ROOTS {
            let src = repo.path(top);
            let meta = match std::fs::symlink_metadata(&src) {
                Ok(meta) => meta,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) => return Err(Error::io(&src, &error)),
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            let dst = staged.root.join(top);
            if meta.file_type().is_dir() {
                copy_tree_readonly(&src, &dst)?;
            } else if meta.file_type().is_file() {
                copy_file_readonly(&src, &dst)?;
            }
        }
        Ok(staged)
    }

    fn repo(&self, tooling: &Path) -> Repo {
        Repo::new(self.root.clone(), Some(tooling.to_path_buf()))
    }
}

const STAGED_VISIBLE_ROOTS: [&str; 4] = ["AGENTS.md", "docs", "quality", "specs"];

fn copy_file_readonly(src: &Path, dst: &Path) -> Result<()> {
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent).map_err(|error| Error::io(parent, &error))?;
    }
    std::fs::copy(src, dst).map_err(|error| Error::io(dst, &error))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dst, std::fs::Permissions::from_mode(0o444))
            .map_err(|error| Error::io(dst, &error))?;
    }
    Ok(())
}

fn copy_tree_readonly(src: &Path, dst: &Path) -> Result<()> {
    let src_meta = match std::fs::symlink_metadata(src) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(Error::io(src, &error)),
    };
    if src_meta.file_type().is_symlink() || !src_meta.file_type().is_dir() {
        return Ok(());
    }
    std::fs::create_dir_all(dst).map_err(|error| Error::io(dst, &error))?;
    for entry in std::fs::read_dir(src).map_err(|error| Error::io(src, &error))? {
        let entry = entry.map_err(|error| Error::io(src, &error))?;
        let name = entry.file_name();
        if name == "node_modules" {
            continue;
        }
        let path = entry.path();
        let meta = std::fs::symlink_metadata(&path).map_err(|error| Error::io(&path, &error))?;
        if meta.file_type().is_symlink() {
            continue;
        }
        let target = dst.join(&name);
        if meta.file_type().is_dir() {
            copy_tree_readonly(&path, &target)?;
        } else if meta.file_type().is_file() {
            copy_file_readonly(&path, &target)?;
        }
    }
    Ok(())
}

#[cfg(unix)]
fn make_tree_removable(dir: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if let Ok(meta) = std::fs::symlink_metadata(&path)
                && meta.file_type().is_dir()
            {
                make_tree_removable(&path);
            }
        }
    }
}

impl Drop for StagedAcceptance {
    fn drop(&mut self) {
        #[cfg(unix)]
        make_tree_removable(&self.root);
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn effective_playwright_config(repo: &Repo) -> PathBuf {
    let tooling_cfg = repo
        .tooling
        .join(repo::ACCEPTANCE)
        .join("playwright.config.ts");
    if tooling_cfg.is_file() {
        tooling_cfg
    } else {
        repo.path(repo::ACCEPTANCE).join("playwright.config.ts")
    }
}

fn validate_run_status(report: &Value) -> Result<()> {
    match report.get("status").and_then(Value::as_str) {
        Some("passed" | "failed") => Ok(()),
        Some(status) => Err(Error::new(format!(
            "the test runner did not complete (status {status:?}); re-run `aperture dev spec lock`"
        ))),
        None => Err(Error::new(
            "the test runner report is missing its completion status; re-run `aperture dev spec lock`",
        )),
    }
}

pub fn run(repo: &Repo, spec: &SpecDir, product: &Path) -> Result<Value> {
    run_with_cwd(repo, spec, product, None)
}

static PROOF_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn unique_compose_project() -> String {
    let pid = std::process::id();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let seq = PROOF_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("aperture-red-{pid}-{nanos}-{seq}")
}

fn allocate_edge_port() -> Result<u16> {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0))
        .map_err(|error| Error::new(format!("cannot allocate isolated RED edge port: {error}")))?;
    let port = listener
        .local_addr()
        .map_err(|error| Error::new(format!("cannot inspect isolated RED edge port: {error}")))?
        .port();
    Ok(port)
}

const DOCKER_PROBE_TIMEOUT: Duration = Duration::from_secs(5);
const DOCKER_PROBE_POLL: Duration = Duration::from_millis(20);

enum ProbeError {
    Unavailable(Error),
    TimedOut(Error),
}

fn run_bounded_probe(
    docker: &Path,
    args: &[&str],
    project: &str,
    deadline: Instant,
) -> std::result::Result<(std::process::ExitStatus, Vec<u8>), ProbeError> {
    if Instant::now() >= deadline {
        return Err(ProbeError::TimedOut(Error::new(format!(
            "timed out inspecting Docker resources for RED proof Compose project {project}"
        ))));
    }
    let mut stdout_file = tempfile::tempfile().map_err(|error| {
        ProbeError::Unavailable(Error::new(format!(
            "cannot inspect Docker resources for RED proof Compose project {project}: {error}"
        )))
    })?;
    let stdout_stdio = stdout_file.try_clone().map(Stdio::from).map_err(|error| {
        ProbeError::Unavailable(Error::new(format!(
            "cannot inspect Docker resources for RED proof Compose project {project}: {error}"
        )))
    })?;
    let mut child = Command::new(docker)
        .args(args)
        .stdin(Stdio::null())
        .stdout(stdout_stdio)
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| {
            ProbeError::Unavailable(Error::new(format!(
                "cannot inspect Docker resources for RED proof Compose project {project}: {error}"
            )))
        })?;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                let now = Instant::now();
                if now >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(ProbeError::TimedOut(Error::new(format!(
                        "timed out inspecting Docker resources for RED proof Compose project {project}"
                    ))));
                }
                std::thread::sleep(DOCKER_PROBE_POLL.min(deadline - now));
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(ProbeError::Unavailable(Error::new(format!(
                    "cannot inspect Docker resources for RED proof Compose project {project}: {error}"
                ))));
            }
        }
    };
    let mut stdout = Vec::new();
    stdout_file
        .seek(SeekFrom::Start(0))
        .and_then(|_| stdout_file.read_to_end(&mut stdout))
        .map_err(|error| {
            ProbeError::Unavailable(Error::new(format!(
                "cannot inspect Docker resources for RED proof Compose project {project}: {error}"
            )))
        })?;
    Ok((status, stdout))
}

struct ProofCompose {
    project: String,
    edge_port: u16,
    compose_file: Option<PathBuf>,
    env_file: Option<PathBuf>,
    cleanup_on_drop: bool,
    docker_available_before: bool,
    docker_before_timed_out: bool,
}

impl ProofCompose {
    fn new(product_cwd: Option<&Path>, cleanup_on_drop: bool) -> Result<Self> {
        let compose_file = product_cwd
            .map(|cwd| cwd.join("deploy/compose/compose.yaml"))
            .filter(|path| path.is_file());
        let env_file = product_cwd.map(|cwd| cwd.join("deploy/config/.env"));
        let mut proof = Self {
            project: unique_compose_project(),
            edge_port: allocate_edge_port()?,
            compose_file,
            env_file,
            cleanup_on_drop,
            docker_available_before: false,
            docker_before_timed_out: false,
        };
        if cleanup_on_drop {
            proof.record_before_probe(Path::new("docker"));
        }
        Ok(proof)
    }

    fn record_before_probe(&mut self, docker: &Path) {
        self.record_before_probe_with_timeout(docker, DOCKER_PROBE_TIMEOUT);
    }

    fn record_before_probe_with_timeout(&mut self, docker: &Path, timeout: Duration) {
        if self.project.starts_with("aperture-red-") {
            match self.probe_labeled_resources_with_timeout(docker, timeout) {
                Ok(_) => {
                    self.docker_available_before = true;
                    self.docker_before_timed_out = false;
                }
                Err(ProbeError::TimedOut(_)) => {
                    self.docker_available_before = false;
                    self.docker_before_timed_out = true;
                }
                Err(ProbeError::Unavailable(_)) => {
                    self.docker_available_before = false;
                    self.docker_before_timed_out = false;
                }
            }
        }
    }

    fn apply(&self, command: &mut Command) {
        let port = self.edge_port.to_string();
        command
            .env("COMPOSE_PROJECT_NAME", &self.project)
            .env("ACCEPTANCE_COMPOSE_PROJECT", &self.project)
            .env("ACCEPTANCE_EDGE_PORT", &port);
    }

    fn probe_labeled_resources_with_timeout(
        &self,
        docker: &Path,
        timeout: Duration,
    ) -> std::result::Result<bool, ProbeError> {
        let filter = format!("label=com.docker.compose.project={}", self.project);
        let deadline = Instant::now() + timeout;
        let mut first_error = None;
        for args in [
            &["ps", "-a", "-q", "--filter", filter.as_str()][..],
            &["network", "ls", "-q", "--filter", filter.as_str()][..],
            &["volume", "ls", "-q", "--filter", filter.as_str()][..],
        ] {
            let (status, stdout) = match run_bounded_probe(docker, args, &self.project, deadline) {
                Ok(output) => output,
                Err(ProbeError::TimedOut(error)) => return Err(ProbeError::TimedOut(error)),
                Err(ProbeError::Unavailable(error)) => {
                    first_error.get_or_insert(error);
                    continue;
                }
            };
            if !status.success() {
                first_error.get_or_insert_with(|| {
                    Error::new(format!(
                        "failed to inspect Docker resources for RED proof Compose project {} ({status})",
                        self.project
                    ))
                });
                continue;
            }
            if !String::from_utf8_lossy(&stdout).trim().is_empty() {
                return Ok(true);
            }
        }
        if let Some(error) = first_error {
            return Err(ProbeError::Unavailable(error));
        }
        Ok(false)
    }

    fn cleanup_with(&self, docker: &Path) -> Result<()> {
        self.cleanup_with_timeout(docker, DOCKER_PROBE_TIMEOUT)
    }

    fn cleanup_with_timeout(&self, docker: &Path, timeout: Duration) -> Result<()> {
        if !self.project.starts_with("aperture-red-") {
            return Ok(());
        }
        let has_resources = match self.probe_labeled_resources_with_timeout(docker, timeout) {
            Ok(found) => found,
            Err(ProbeError::Unavailable(_))
                if !self.docker_available_before && !self.docker_before_timed_out =>
            {
                return Ok(());
            }
            Err(ProbeError::Unavailable(error) | ProbeError::TimedOut(error)) => return Err(error),
        };
        if !has_resources {
            return Ok(());
        }
        let mut down = Command::new(docker);
        down.arg("compose");
        if let Some(compose_file) = &self.compose_file
            && compose_file.is_file()
        {
            down.arg("-f").arg(compose_file);
            if let Some(env_file) = &self.env_file
                && env_file.is_file()
            {
                down.arg("--env-file").arg(env_file);
            }
        }
        down.args(["-p", &self.project, "down", "--volumes", "--remove-orphans"])
            .env("COMPOSE_PROJECT_NAME", &self.project)
            .env("APERTURE_EDGE_PORT", self.edge_port.to_string());
        let status = down.status().map_err(|error| {
            Error::new(format!(
                "cannot tear down RED proof Compose project {}: {error}",
                self.project
            ))
        })?;
        if !status.success() {
            return Err(Error::new(format!(
                "failed to tear down RED proof Compose project {} ({status})",
                self.project
            )));
        }
        Ok(())
    }

    fn cleanup(&self) -> Result<()> {
        self.cleanup_with(Path::new("docker"))
    }

    fn finish(&mut self) -> Result<()> {
        self.cleanup_on_drop = false;
        self.cleanup()
    }
}

impl Drop for ProofCompose {
    fn drop(&mut self) {
        if self.cleanup_on_drop {
            let _ = self.cleanup();
        }
    }
}

fn run_with_cwd(
    repo: &Repo,
    spec: &SpecDir,
    product: &Path,
    product_cwd: Option<&Path>,
) -> Result<Value> {
    let acceptance = repo.path(repo::ACCEPTANCE);
    let cli = lock::playwright_cli(&acceptance)?;
    let mut proof_compose = ProofCompose::new(product_cwd, true)?;
    let pid = std::process::id();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let output =
        std::env::temp_dir().join(format!("aperture-red-{}-{pid}-{nanos}.json", spec.name));
    let reporter = std::env::temp_dir().join(format!("aperture-red-reporter-{pid}-{nanos}.mjs"));
    crate::error::write(&reporter, REPORTER)?;
    let mut command = Command::new("node");
    command
        .arg(&cli)
        .args([
            "test",
            &format!("--reporter={}", reporter.display()),
            "--pass-with-no-tests",
            &format!("{}/", spec.name),
        ])
        .current_dir(&acceptance)
        .env("APERTURE_RED_REPORT", &output)
        .env("ACCEPTANCE_SPEC", &spec.name)
        .env("ACCEPTANCE_APERTURE", product)
        .env_remove("CI");
    proof_compose.apply(&mut command);
    if let Some(cwd) = product_cwd {
        command.env("ACCEPTANCE_APERTURE_CWD", cwd);
    } else {
        command.env_remove("ACCEPTANCE_APERTURE_CWD");
    }
    let status = command.status();
    let _ = std::fs::remove_file(&reporter);
    let status = status
        .map_err(|error| Error::new(format!("cannot run node {}: {error}", cli.display())))?;
    let text = std::fs::read_to_string(&output).map_err(|error| {
        Error::new(format!(
            "the test runner wrote no report (exit {status}): {error}"
        ))
    })?;
    let _ = std::fs::remove_file(&output);
    let report: Value = serde_json::from_str(&text)
        .map_err(|error| Error::new(format!("bad test runner report: {error}")))?;
    validate_run_status(&report)?;
    proof_compose.finish()?;
    Ok(report)
}

#[derive(Debug)]
pub struct LockResult {
    pub findings: Vec<Finding>,
    pub lock: Option<Lock>,
    pub outcomes: Vec<Outcome>,
    pub product: Option<String>,
}

pub const SHARED_RED_INPUTS: [&str; 9] = [
    "tests/acceptance/_harness/",
    "tests/acceptance/playwright.config.ts",
    "tests/acceptance/package.json",
    "tests/acceptance/tsconfig.json",
    "pnpm-lock.yaml",
    "AGENTS.md",
    "docs/",
    "quality/",
    "specs/",
];

pub fn is_commit_sha(value: &str) -> bool {
    value.len() == 40
        && value
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn short_sha(sha: &str) -> &str {
    sha.get(..12).unwrap_or(sha)
}

fn is_shared_red_path(path: &str) -> bool {
    SHARED_RED_INPUTS
        .iter()
        .any(|prefix| path == *prefix || (prefix.ends_with('/') && path.starts_with(prefix)))
}

fn is_pre_lock_red_path(spec: &SpecDir, lock: &Lock, path: &str) -> bool {
    if path == spec.lock() {
        return false;
    }
    is_shared_red_path(path)
        || path == spec.spec()
        || path == spec.plan()
        || path == spec.disputes()
        || lock.retires.iter().any(|retired| retired.file == path)
}

fn is_post_lock_red_path(spec: &SpecDir, lock: &Lock, path: &str) -> bool {
    is_pre_lock_red_path(spec, lock, path)
        || path == spec.lock()
        || path.starts_with(&format!("{}/", spec.tests()))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReuseDecision {
    NotNeeded,
    MissingRequired {
        reasons: Vec<String>,
    },
    Reusable {
        base: String,
        runner: String,
        tests: usize,
    },
    NeedsFresh {
        reasons: Vec<String>,
    },
    Unverifiable {
        reasons: Vec<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedSelection {
    pub needs_fresh: Vec<String>,
    pub notes: Vec<String>,
}

pub fn select_for_ci(repo: &Repo, trusted_base: &str) -> Result<RedSelection> {
    let base_locked = git::base_locked_specs(&repo.root, trusted_base)?;
    let candidate_specs = repo.specs()?;
    let candidate_names: BTreeSet<&str> = candidate_specs
        .iter()
        .map(|spec| spec.name.as_str())
        .collect();
    for locked_name in &base_locked {
        if check::UNLOCKED_SPECS.contains(&locked_name.as_str()) {
            continue;
        }
        if !candidate_names.contains(locked_name.as_str()) {
            return Err(Error::new(format!(
                "previously locked spec {locked_name} (specs/{locked_name}/acceptance.lock at base {}) was deleted from the candidate; locked specs cannot be silently removed",
                short_sha(trusted_base)
            )));
        }
    }

    let mut needs_fresh = Vec::new();
    let mut notes = Vec::new();
    for dir in candidate_specs {
        if crate::role::BOOTSTRAP_SPECS.contains(&dir.name.as_str()) {
            let state = repo.state(&dir);
            let has_tests = !acceptance::files(repo, &dir)?.is_empty();
            match Lock::load(repo, &dir) {
                Ok(None) if check::requires_lock(&dir, state, has_tests, repo.is_isolated()) => {
                    return Err(Error::new(format!(
                        "{} is missing for bootstrap spec {}",
                        dir.lock(),
                        dir.name
                    )));
                }
                Err(error) => return Err(error),
                Ok(_) => {
                    notes.push(format!(
                        "Spec {} is a bootstrap spec exempt from the RED gate (ADR 0009).",
                        dir.name
                    ));
                    continue;
                }
            }
        }
        match assess_reuse(repo, &dir, Some(trusted_base), None)? {
            ReuseDecision::NotNeeded => {
                notes.push(format!("Spec {} needs no RED proof yet.", dir.name));
            }
            ReuseDecision::Reusable { .. } => {
                notes.push(format!(
                    "Spec {} reuses prior RED proof (trusted ancestry at merge base {trusted_base}, relevant inputs unchanged).",
                    dir.name
                ));
            }
            ReuseDecision::MissingRequired { reasons } | ReuseDecision::NeedsFresh { reasons } => {
                notes.push(format!(
                    "Spec {} requires fresh RED proof: {}",
                    dir.name,
                    reasons.join("; ")
                ));
                needs_fresh.push(dir.name);
            }
            ReuseDecision::Unverifiable { reasons } => {
                return Err(Error::new(format!(
                    "cannot verify RED reuse for spec {}: {}",
                    dir.name,
                    reasons.join("; ")
                )));
            }
        }
    }
    Ok(RedSelection { needs_fresh, notes })
}

pub fn assess_reuse(
    repo: &Repo,
    spec: &SpecDir,
    trusted_base: Option<&str>,
    integrity_clean: Option<bool>,
) -> Result<ReuseDecision> {
    let state = repo.state(spec);
    let has_tests = !acceptance::files(repo, spec)?.is_empty();
    let lock_on_base = trusted_base.is_some_and(|base| {
        git::succeeds(
            &repo.root,
            &["cat-file", "-e", &format!("{base}:{}", spec.lock())],
        )
    });
    let lock = match Lock::load(repo, spec) {
        Ok(Some(lock)) => lock,
        Ok(None) => {
            if !check::requires_lock(spec, state, has_tests, repo.is_isolated()) && !lock_on_base {
                return Ok(ReuseDecision::NotNeeded);
            }
            return Ok(ReuseDecision::MissingRequired {
                reasons: vec![format!("{} is missing for spec {}", spec.lock(), spec.name)],
            });
        }
        Err(error) => {
            return Ok(ReuseDecision::Unverifiable {
                reasons: vec![error.to_string()],
            });
        }
    };

    let mut unverifiable = Vec::new();
    let mut reasons = Vec::new();
    let Some(base) = trusted_base else {
        unverifiable.push(
            "no explicit --base and neither origin/main nor main exists; cannot establish trusted RED ancestry"
                .to_owned(),
        );
        return Ok(ReuseDecision::Unverifiable {
            reasons: unverifiable,
        });
    };

    match git::is_shallow(&repo.root) {
        Ok(true) => reasons.push(
            "shallow Git repository cannot verify trusted RED ancestry and unchanged relevant inputs"
                .to_owned(),
        ),
        Ok(false) => {}
        Err(error) => unverifiable.push(format!(
            "cannot verify repository depth for RED reuse: {error}"
        )),
    }
    if !lock_on_base {
        reasons.push(format!(
            "{} did not exist at base {}; fresh RED proof required",
            spec.lock(),
            short_sha(base)
        ));
    }
    let valid_ancestor =
        is_commit_sha(&lock.base) && git::is_ancestor(&repo.root, &lock.base, base);
    if !valid_ancestor {
        reasons.push(format!(
            "lock.base {} is not a trusted ancestor of base {}",
            lock.base,
            short_sha(base)
        ));
    }

    let dirty = match git::dirty_paths(&repo.root) {
        Ok(paths) => Some(paths),
        Err(error) => {
            unverifiable.push(format!(
                "cannot inspect working-tree changes for RED reuse: {error}"
            ));
            None
        }
    };
    if lock_on_base {
        match git::last_commit_touching(&repo.root, base, &spec.lock()) {
            Ok(Some(lock_commit)) => {
                let ancestor_of_lock = is_commit_sha(&lock.base)
                    && git::is_ancestor(&repo.root, &lock.base, &lock_commit);
                if !ancestor_of_lock {
                    reasons.push(format!(
                        "lock.base {} is not an ancestor of lock commit {}",
                        lock.base,
                        short_sha(&lock_commit)
                    ));
                } else {
                    match git::diff_paths_between(&repo.root, &lock.base, &lock_commit) {
                        Ok(changed) => {
                            let relevant: Vec<String> = changed
                                .into_iter()
                                .filter(|path| is_pre_lock_red_path(spec, &lock, path))
                                .collect();
                            if !relevant.is_empty() {
                                reasons.push(format!(
                                    "relevant RED inputs changed between lock.base {} and lock commit {}: {}",
                                    short_sha(&lock.base),
                                    short_sha(&lock_commit),
                                    relevant.join(", ")
                                ));
                            }
                        }
                        Err(error) => unverifiable.push(format!(
                            "cannot check relevant RED inputs between {} and {}: {error}",
                            short_sha(&lock.base),
                            short_sha(&lock_commit)
                        )),
                    }
                }
                match git::diff_paths_between(&repo.root, &lock_commit, "HEAD") {
                    Ok(mut changed) => {
                        if let Some(dirty) = &dirty {
                            for path in dirty {
                                if !changed.contains(path) {
                                    changed.push(path.clone());
                                }
                            }
                        }
                        let relevant: Vec<String> = changed
                            .into_iter()
                            .filter(|path| is_post_lock_red_path(spec, &lock, path))
                            .collect();
                        if !relevant.is_empty() {
                            reasons.push(format!(
                                "relevant RED inputs changed since lock commit {}: {}",
                                short_sha(&lock_commit),
                                relevant.join(", ")
                            ));
                        }
                    }
                    Err(error) => unverifiable.push(format!(
                        "cannot check relevant RED inputs since {}: {error}",
                        short_sha(&lock_commit)
                    )),
                }
            }
            Ok(None) => unverifiable.push(format!(
                "cannot find the commit introducing {} in base {}",
                spec.lock(),
                short_sha(base)
            )),
            Err(error) => unverifiable.push(format!(
                "cannot inspect history for {} in base {}: {error}",
                spec.lock(),
                short_sha(base)
            )),
        }
    } else {
        match git::diff_paths_between(&repo.root, base, "HEAD") {
            Ok(mut changed) => {
                if let Some(dirty) = &dirty {
                    for path in dirty {
                        if !changed.contains(path) {
                            changed.push(path.clone());
                        }
                    }
                }
                let relevant: Vec<String> = changed
                    .into_iter()
                    .filter(|path| is_post_lock_red_path(spec, &lock, path))
                    .collect();
                if !relevant.is_empty() {
                    reasons.push(format!(
                        "relevant RED inputs changed since {}: {}",
                        short_sha(base),
                        relevant.join(", ")
                    ));
                }
            }
            Err(error) => unverifiable.push(format!(
                "cannot check changed RED inputs against {base}: {error}"
            )),
        }
    }

    let clean = match integrity_clean {
        Some(clean) => clean,
        None => {
            let checker = Checker::new(repo)?;
            let doc = SpecDoc::load(repo, spec)?;
            let cases = acceptance::cases(repo, spec)?;
            checker.integrity(&doc, &lock, &cases)?.is_empty()
        }
    };
    if !clean {
        reasons.push("acceptance-integrity reported mismatches against acceptance.lock".to_owned());
    }

    match lock::runner_version(repo) {
        Ok(installed) if installed != lock.runner => reasons.push(format!(
            "installed runner {:?} differs from locked runner {:?}",
            installed, lock.runner
        )),
        Ok(_) => {}
        Err(error) => unverifiable.push(format!(
            "cannot verify installed runner against lock: {error}"
        )),
    }

    if !unverifiable.is_empty() {
        Ok(ReuseDecision::Unverifiable {
            reasons: unverifiable,
        })
    } else if reasons.is_empty() {
        Ok(ReuseDecision::Reusable {
            base: lock.base,
            runner: lock.runner,
            tests: lock.tests.len(),
        })
    } else {
        Ok(ReuseDecision::NeedsFresh { reasons })
    }
}

fn base_advance_allowed(repo: &Repo, spec: &SpecDir, committed: &Lock, proven_base: &str) -> bool {
    if committed.base == proven_base {
        return true;
    }
    if !matches!(git::is_shallow(&repo.root), Ok(false))
        || !is_commit_sha(&committed.base)
        || !git::is_ancestor(&repo.root, &committed.base, proven_base)
    {
        return false;
    }
    if git::succeeds(
        &repo.root,
        &[
            "cat-file",
            "-e",
            &format!("{}:{}", committed.base, spec.lock()),
        ],
    ) {
        return false;
    }
    let Ok(pre_diff) = git::diff_paths_between(&repo.root, &committed.base, proven_base) else {
        return false;
    };
    if pre_diff
        .iter()
        .any(|path| is_pre_lock_red_path(spec, committed, path))
    {
        return false;
    }
    if let Ok(Some(base_lock_text)) = git::show_file(&repo.root, proven_base, &spec.lock()) {
        let Ok(base_lock) = serde_json::from_str::<Lock>(&base_lock_text) else {
            return false;
        };
        if base_lock.base != committed.base {
            return false;
        }
        let Ok(Some(lock_commit)) =
            git::last_commit_touching(&repo.root, proven_base, &spec.lock())
        else {
            return false;
        };
        let Ok(post_diff) = git::diff_paths_between(&repo.root, &lock_commit, proven_base) else {
            return false;
        };
        if post_diff
            .iter()
            .any(|path| is_post_lock_red_path(spec, committed, path))
        {
            return false;
        }
    }
    true
}

fn differences_with_base(committed: &Lock, proven: &Lock, base_same: bool) -> Vec<String> {
    let mut fields = Vec::new();
    let mut compare = |name: &str, same: bool, detail: String| {
        if !same {
            fields.push(format!("{name} ({detail})"));
        }
    };
    compare(
        "version",
        committed.version == proven.version,
        format!("lock {}, proven {}", committed.version, proven.version),
    );
    compare(
        "spec",
        committed.spec == proven.spec,
        format!("lock {:?}, proven {:?}", committed.spec, proven.spec),
    );
    compare(
        "base",
        base_same,
        format!("lock {}, proven at {}", committed.base, proven.base),
    );
    compare(
        "runner",
        committed.runner == proven.runner,
        format!("lock {:?}, installed {:?}", committed.runner, proven.runner),
    );
    compare(
        "harness",
        committed.harness == proven.harness,
        "the harness files or their hashes differ".to_owned(),
    );
    compare(
        "tests",
        committed.tests == proven.tests,
        "the test files or their hashes differ".to_owned(),
    );
    compare(
        "retires",
        committed.retires == proven.retires,
        "the retired tests differ".to_owned(),
    );
    compare(
        "support",
        committed.support == proven.support,
        "the support files or their hashes differ".to_owned(),
    );
    fields
}

pub fn differences(committed: &Lock, proven: &Lock) -> Vec<String> {
    differences_with_base(committed, proven, committed.base == proven.base)
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct LoadedPolicy {
    glossary_sha256: String,
    rules_sha256: String,
}

impl LoadedPolicy {
    fn from_sources(rules_text: &str, glossary_text: &str) -> Self {
        Self {
            glossary_sha256: lock::sha256_bytes(glossary_text.as_bytes()),
            rules_sha256: lock::sha256_bytes(rules_text.as_bytes()),
        }
    }
}

fn collect_visible_tree_hashes(
    root: &Path,
    dir: &Path,
    out: &mut BTreeMap<PathBuf, String>,
) -> Result<()> {
    let meta = match std::fs::symlink_metadata(dir) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(Error::io(dir, &error)),
    };
    if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
        return Ok(());
    }
    for entry in std::fs::read_dir(dir).map_err(|error| Error::io(dir, &error))? {
        let entry = entry.map_err(|error| Error::io(dir, &error))?;
        let name = entry.file_name();
        if name == "node_modules" {
            continue;
        }
        let path = entry.path();
        let entry_meta =
            std::fs::symlink_metadata(&path).map_err(|error| Error::io(&path, &error))?;
        if entry_meta.file_type().is_symlink() {
            continue;
        }
        if entry_meta.file_type().is_dir() {
            collect_visible_tree_hashes(root, &path, out)?;
        } else if entry_meta.file_type().is_file()
            && let Ok(rel) = path.strip_prefix(root)
        {
            out.insert(rel.to_path_buf(), lock::sha256(&path)?);
        }
    }
    Ok(())
}

fn collect_visible_hashes(root: &Path, out: &mut BTreeMap<PathBuf, String>) -> Result<()> {
    for top in STAGED_VISIBLE_ROOTS {
        let path = root.join(top);
        let meta = match std::fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(Error::io(&path, &error)),
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.file_type().is_dir() {
            collect_visible_tree_hashes(root, &path, out)?;
        } else if meta.file_type().is_file() {
            out.insert(PathBuf::from(top), lock::sha256(&path)?);
        }
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct InputSnapshot {
    runner: String,
    harness: BTreeMap<String, String>,
    support: BTreeMap<String, String>,
    tests: BTreeMap<String, String>,
    retires: BTreeMap<String, String>,
    config: BTreeMap<String, String>,
    visible: BTreeMap<PathBuf, String>,
    docs: BTreeMap<String, String>,
}

impl InputSnapshot {
    fn capture_before(
        exec_repo: &Repo,
        source_repo: &Repo,
        doc: &SpecDoc,
        loaded_policy: Option<&LoadedPolicy>,
    ) -> Result<Self> {
        Self::capture_inner(exec_repo, source_repo, doc, true, true, loaded_policy)
    }

    fn capture_staged(exec_repo: &Repo, source_repo: &Repo, doc: &SpecDoc) -> Result<Self> {
        Self::capture_inner(exec_repo, source_repo, doc, true, false, None)
    }

    fn capture_source(source_repo: &Repo, doc: &SpecDoc) -> Result<Self> {
        Self::capture_inner(source_repo, source_repo, doc, false, false, None)
    }

    fn capture_inner(
        exec_repo: &Repo,
        source_repo: &Repo,
        doc: &SpecDoc,
        is_staged: bool,
        use_loaded_doc: bool,
        loaded_policy: Option<&LoadedPolicy>,
    ) -> Result<Self> {
        let runner = lock::runner_version(exec_repo)?;
        let harness = lock::harness(exec_repo)?;
        let support = lock::support(exec_repo, &doc.dir)?;
        let mut tests = BTreeMap::new();
        for file in acceptance::files(exec_repo, &doc.dir)? {
            tests.insert(file.clone(), lock::sha256(&exec_repo.path(&file))?);
        }
        let mut retires = BTreeMap::new();
        for entry in &doc.supersedes {
            if let Ok(target) = source_repo.resolve(&entry.spec) {
                for file in acceptance::files(source_repo, &target)? {
                    retires.insert(file.clone(), lock::sha256(&source_repo.path(&file))?);
                }
            }
        }
        let mut config = BTreeMap::new();
        for rel in ["package.json", "tsconfig.json"] {
            let key = format!("{}/{rel}", repo::ACCEPTANCE);
            let path = exec_repo.path(&key);
            if path.is_file() {
                config.insert(key, lock::sha256(&path)?);
            }
        }
        let pw_key = format!("{}/playwright.config.ts", repo::ACCEPTANCE);
        let pw_path = if is_staged {
            exec_repo.path(&pw_key)
        } else {
            effective_playwright_config(source_repo)
        };
        if pw_path.is_file() {
            config.insert(pw_key, lock::sha256(&pw_path)?);
        }
        let mut visible = BTreeMap::new();
        collect_visible_hashes(&exec_repo.root, &mut visible)?;
        let mut docs = BTreeMap::new();
        if use_loaded_doc {
            docs.insert(doc.dir.spec(), lock::sha256_bytes(doc.text.as_bytes()));
            if let Some(plan) = &doc.plan {
                docs.insert(doc.dir.plan(), lock::sha256_bytes(plan.as_bytes()));
            }
        } else {
            let spec_path = source_repo.path(&doc.dir.spec());
            if spec_path.is_file() {
                docs.insert(doc.dir.spec(), lock::sha256(&spec_path)?);
            }
            let plan_path = source_repo.path(&doc.dir.plan());
            if plan_path.is_file() {
                docs.insert(doc.dir.plan(), lock::sha256(&plan_path)?);
            }
        }
        if let Some(policy) = loaded_policy {
            docs.insert(
                "docs/glossary.md".to_owned(),
                policy.glossary_sha256.clone(),
            );
            docs.insert(
                crate::rules::REVIEW_RULES.to_owned(),
                policy.rules_sha256.clone(),
            );
        } else {
            let glossary_path = source_repo.path("docs/glossary.md");
            if glossary_path.is_file() {
                docs.insert("docs/glossary.md".to_owned(), lock::sha256(&glossary_path)?);
            }
            let rules_path = source_repo.tooling.join(crate::rules::REVIEW_RULES);
            if rules_path.is_file() {
                docs.insert(
                    crate::rules::REVIEW_RULES.to_owned(),
                    lock::sha256(&rules_path)?,
                );
            }
        }
        for entry in &doc.supersedes {
            if let Ok(target) = source_repo.resolve(&entry.spec) {
                let target_spec = source_repo.path(&target.spec());
                if target_spec.is_file() {
                    docs.insert(target.spec(), lock::sha256(&target_spec)?);
                }
            }
        }
        Ok(Self {
            runner,
            harness,
            support,
            tests,
            retires,
            config,
            visible,
            docs,
        })
    }

    fn drift(&self, after: &Self) -> Vec<String> {
        let mut changes = Vec::new();
        if self.runner != after.runner {
            changes.push(format!("runner ({:?} -> {:?})", self.runner, after.runner));
        }
        for (label, before, now) in [
            ("test", &self.tests, &after.tests),
            ("harness", &self.harness, &after.harness),
            ("support", &self.support, &after.support),
            ("retired test", &self.retires, &after.retires),
            ("config", &self.config, &after.config),
            ("spec input", &self.docs, &after.docs),
        ] {
            let keys: BTreeSet<&String> = before.keys().chain(now.keys()).collect();
            for key in keys {
                if before.get(key) != now.get(key) {
                    changes.push(format!("{label} {key}"));
                }
            }
        }
        let visible_keys: BTreeSet<&PathBuf> =
            self.visible.keys().chain(after.visible.keys()).collect();
        for key in visible_keys {
            if self.visible.get(key) != after.visible.get(key) {
                changes.push(format!("visible input {}", key.display()));
            }
        }
        changes
    }
}

fn template_chunks(template: &str) -> Vec<&str> {
    let mut chunks = Vec::new();
    let bytes = template.as_bytes();
    let mut start = 0;
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i] == b'$' && bytes[i + 1] == b'{' {
            chunks.push(&template[start..i]);
            i += 2;
            let mut depth = 1usize;
            while i < bytes.len() && depth > 0 {
                match bytes[i] {
                    b'{' => depth += 1,
                    b'}' => depth -= 1,
                    _ => {}
                }
                i += 1;
            }
            start = i;
        } else {
            i += 1;
        }
    }
    chunks.push(&template[start..]);
    chunks
}

fn template_matches(template: &str, title: &str) -> bool {
    let chunks = template_chunks(template);
    let Some((first, rest)) = chunks.split_first() else {
        return false;
    };
    let Some(mut cursor) = title.strip_prefix(first) else {
        return false;
    };
    let Some((last, middle)) = rest.split_last() else {
        return cursor.is_empty();
    };
    for part in middle {
        let Some(pos) = cursor.find(part) else {
            return false;
        };
        cursor = &cursor[pos + part.len()..];
    }
    cursor.ends_with(last)
}

fn outcome_matches_case(outcome: &Outcome, case: &acceptance::TestCase) -> bool {
    if outcome.file != case.file {
        return false;
    }
    if let Some(line) = outcome.line
        && line != case.line
    {
        return false;
    }
    if case.title.contains("${") {
        !case.tags.is_empty()
            && case
                .tags
                .iter()
                .all(|tag| markdown::contains_exact(&outcome.title, tag))
            && template_matches(&case.title, &outcome.title)
    } else {
        outcome.title == case.title
    }
}

fn matching_scenario<'a>(
    case: &acceptance::TestCase,
    scenarios: &'a [crate::scenarios::Scenario],
) -> Option<&'a crate::scenarios::Scenario> {
    scenarios.iter().find(|scenario| {
        scenario
            .ac_tag()
            .is_some_and(|tag| case.tags.iter().any(|case_tag| case_tag == tag))
    })
}

fn cross_check_outcomes_with_scenarios(
    cases: &[acceptance::TestCase],
    outcomes: &[Outcome],
    scenarios: &[crate::scenarios::Scenario],
) -> Vec<Finding> {
    let mut findings = Vec::new();
    for case in cases {
        let matched: Vec<&Outcome> = outcomes
            .iter()
            .filter(|outcome| outcome_matches_case(outcome, case))
            .collect();
        if matched.is_empty() {
            findings.push(
                Finding::new(
                    RED,
                    format!("{}: test {:?} did not run", case.file, case.title),
                )
                .at(&case.file),
            );
            continue;
        }
        let Some(scenario) = matching_scenario(case, scenarios) else {
            continue;
        };
        if !scenario.outline {
            if matched.len() != 1 {
                findings.push(
                    Finding::new(
                        RED,
                        format!(
                            "{}: test {:?} ran {} time(s), expected 1",
                            case.file,
                            case.title,
                            matched.len()
                        ),
                    )
                    .at(&case.file),
                );
            }
            continue;
        }
        if scenario.examples == 0 {
            findings.push(
                Finding::new(
                    RED,
                    format!(
                        "{}: Scenario Outline {} has no Examples rows",
                        case.file,
                        scenario.ac_tag().unwrap_or(&scenario.title)
                    ),
                )
                .at(&case.file),
            );
            continue;
        }
        let expected = scenario.examples;
        let tag = scenario.ac_tag().unwrap_or_default();
        let mut seen = BTreeSet::new();
        let mut duplicates = Vec::new();
        let mut unknown = Vec::new();
        for outcome in &matched {
            match outline_row_id(&outcome.title, tag) {
                Some(row) if row <= expected => {
                    if !seen.insert(row) && !duplicates.contains(&row) {
                        duplicates.push(row);
                    }
                }
                Some(row) => unknown.push(format!("row {row}")),
                None => unknown.push(format!("{:?}", outcome.title)),
            }
        }
        if !unknown.is_empty() {
            findings.push(
                Finding::new(
                    RED,
                    format!(
                        "{}: test {:?} reported unknown outline row(s): {}",
                        case.file,
                        case.title,
                        unknown.join(", ")
                    ),
                )
                .at(&case.file),
            );
        }
        if !duplicates.is_empty() {
            let list: Vec<String> = duplicates.iter().map(|row| format!("row {row}")).collect();
            findings.push(
                Finding::new(
                    RED,
                    format!(
                        "{}: test {:?} reported duplicate outline row(s): {}",
                        case.file,
                        case.title,
                        list.join(", ")
                    ),
                )
                .at(&case.file),
            );
        }
        let missing_rows: Vec<String> = (1..=expected)
            .filter(|row| !seen.contains(row))
            .map(|row| format!("row {row}"))
            .collect();
        if !missing_rows.is_empty() {
            findings.push(
                Finding::new(
                    RED,
                    format!(
                        "{}: test {:?} is missing outline row(s): {}",
                        case.file,
                        case.title,
                        missing_rows.join(", ")
                    ),
                )
                .at(&case.file),
            );
        }
    }
    for outcome in outcomes {
        if !cases.iter().any(|case| outcome_matches_case(outcome, case)) {
            findings.push(
                Finding::new(
                    RED,
                    format!(
                        "{}: reported test {:?} was not discovered by scenario-trace",
                        outcome.file, outcome.title
                    ),
                )
                .at(&outcome.file),
            );
        }
    }
    findings
}

pub fn cross_check_outcomes(cases: &[acceptance::TestCase], outcomes: &[Outcome]) -> Vec<Finding> {
    cross_check_outcomes_with_scenarios(cases, outcomes, &[])
}

fn check_execution_hashes(
    outcomes: &[Outcome],
    expected_tests: &BTreeMap<String, String>,
) -> Vec<Finding> {
    let mut findings = Vec::new();
    for outcome in outcomes {
        let Some(expected_sha) = expected_tests.get(&outcome.file) else {
            continue;
        };
        let mut missing = Vec::new();
        let mut mismatched = false;
        match outcome.file_sha256_begin.as_deref() {
            None => missing.push("begin"),
            Some(sha) if sha != expected_sha => mismatched = true,
            Some(_) => {}
        }
        match outcome.file_sha256_end.as_deref() {
            None => missing.push("end"),
            Some(sha) if sha != expected_sha => mismatched = true,
            Some(_) => {}
        }
        if !missing.is_empty() {
            findings.push(
                Finding::new(
                    RED,
                    format!(
                        "{}: missing test-file hash at execution {} checkpoint; re-run `aperture dev spec lock`",
                        outcome.file,
                        missing.join(" and ")
                    ),
                )
                .at(&outcome.file),
            );
        }
        if mismatched {
            findings.push(
                Finding::new(
                    RED,
                    format!(
                        "{}: executed test bytes differed from the staged snapshot during RED proof",
                        outcome.file
                    ),
                )
                .at(&outcome.file),
            );
        }
    }
    findings
}

fn select_product_base(
    repo: &Repo,
    spec: &SpecDir,
    trusted_base: &str,
    check_only: bool,
) -> Result<String> {
    let Some(base_lock_text) = git::show_file(&repo.root, trusted_base, &spec.lock())? else {
        return Ok(trusted_base.to_owned());
    };
    let base_lock: Lock = serde_json::from_str(&base_lock_text).map_err(|error| {
        Error::new(format!(
            "{} at trusted base {}: {error}",
            spec.lock(),
            short_sha(trusted_base)
        ))
    })?;
    if !is_commit_sha(&base_lock.base)
        || !git::is_ancestor(&repo.root, &base_lock.base, trusted_base)
    {
        return Err(Error::new(format!(
            "{} at trusted base {} records untrusted base {}",
            spec.lock(),
            short_sha(trusted_base),
            base_lock.base
        )));
    }
    if git::succeeds(
        &repo.root,
        &[
            "cat-file",
            "-e",
            &format!("{}:{}", base_lock.base, spec.lock()),
        ],
    ) {
        return Err(Error::new(format!(
            "{} already existed at its recorded base {}; cannot establish a pre-feature product revision",
            spec.lock(),
            short_sha(&base_lock.base)
        )));
    }
    let local_path = repo.path(&spec.lock());
    if local_path.is_file() {
        let text = crate::error::read(&local_path)?;
        match serde_json::from_str::<Lock>(&text) {
            Ok(candidate) if candidate.base != base_lock.base => {
                return Err(Error::new(format!(
                    "{} shifted base from trusted {} to {}; existing delivered locks must keep their pre-feature base",
                    spec.lock(),
                    short_sha(&base_lock.base),
                    short_sha(&candidate.base)
                )));
            }
            Ok(_) => {}
            Err(error) if check_only => {
                return Err(Error::new(format!("{}: {error}", spec.lock())));
            }
            Err(_) => {}
        }
    }
    Ok(base_lock.base)
}

struct SpecWriterLock {
    file: std::fs::File,
}

impl SpecWriterLock {
    fn acquire(repo: &Repo, spec: &SpecDir) -> Result<Self> {
        #[cfg(unix)]
        let path = repo.path(&spec.dir());
        #[cfg(not(unix))]
        let path = repo.path(&spec.spec());
        let file = std::fs::File::open(&path).map_err(|error| Error::io(&path, &error))?;
        match file.try_lock() {
            Ok(()) => Ok(Self { file }),
            Err(std::fs::TryLockError::WouldBlock) => Err(Error::new(format!(
                "another `aperture dev spec lock` is already running for spec {}; wait for it to finish before retrying",
                spec.name
            ))),
            Err(std::fs::TryLockError::Error(error)) => Err(Error::io(&path, &error)),
        }
    }
}

impl Drop for SpecWriterLock {
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}

pub fn lock(
    repo: &Repo,
    spec: &SpecDir,
    base: Option<&str>,
    check_only: bool,
) -> Result<LockResult> {
    let isolated = if repo.is_isolated() {
        let metadata = IsolatedMetadata::load(repo)?;
        if check_only {
            return Err(Error::new(
                "cannot run `spec lock --check` inside an isolated test-author directory; verify acceptance.lock against the real base in a full checkout or CI",
            ));
        }
        if spec.name != metadata.spec {
            return Err(Error::new(format!(
                "this isolated test-author directory is bound to spec {}, not {}",
                metadata.spec, spec.name
            )));
        }
        if let Some(requested) = base
            && requested != metadata.base
        {
            return Err(Error::new(format!(
                "this isolated test-author directory is pinned to base {}, not {requested}",
                metadata.base
            )));
        }
        let staged = metadata.stage_product(repo)?;
        Some((metadata, staged))
    } else {
        None
    };
    let _writer_lock = if check_only {
        None
    } else {
        Some(SpecWriterLock::acquire(repo, spec)?)
    };
    let rules_text = crate::error::read(&repo.tooling.join(crate::rules::REVIEW_RULES))?;
    let glossary_text = crate::error::read(&repo.path("docs/glossary.md"))?;
    let loaded_policy = LoadedPolicy::from_sources(&rules_text, &glossary_text);
    let checker = Checker::from_sources(repo, &rules_text, &glossary_text)?;
    let doc = SpecDoc::load(repo, spec)?;
    let staged_exec = StagedAcceptance::create(repo, spec)?;
    let exec_repo = staged_exec.repo(&repo.tooling);
    let snapshot_before =
        InputSnapshot::capture_before(&exec_repo, repo, &doc, Some(&loaded_policy))?;
    let cases = acceptance::cases(&exec_repo, spec)?;
    let mut findings = checker.structure(&doc)?;
    findings.extend(checker.glossary(&doc));
    findings.extend(check::trace(&doc, &cases));
    findings.extend(checker.trace_supersedes(&doc, &cases)?);
    if !findings.is_empty() {
        return Ok(LockResult {
            findings,
            lock: None,
            outcomes: Vec::new(),
            product: None,
        });
    }
    let (base, described, report) = if let Some((metadata, staged)) = isolated {
        let sha = metadata
            .product
            .as_ref()
            .map_or("", |product| product.sha256.as_str());
        let described = Some(format!(
            "the product is the pinned binary at {} (base {}, sha256 {})",
            repo::ISOLATED_PRODUCT,
            metadata.base,
            sha
        ));
        let report = run_with_cwd(&exec_repo, spec, staged.binary(), None)?;
        drop(staged);
        (metadata.base, described, report)
    } else {
        let trusted_base = git::trusted_base(&repo.root, base)?.ok_or_else(|| {
            Error::new(
                "no explicit --base and neither origin/main nor main exists; pass --base <ref>",
            )
        })?;
        let product_base = select_product_base(repo, spec, &trusted_base, check_only)?;
        let product = Product::at(repo, &product_base)?;
        let described = Some(product.description(&product_base));
        let report = run_with_cwd(
            &exec_repo,
            spec,
            &product.binary(),
            Some(product.worktree()),
        )?;
        drop(product);
        (product_base, described, report)
    };
    for error in report
        .get("errors")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        findings.push(Finding::new(
            RED,
            format!(
                "the test runner failed: {}",
                first_line(error["message"].as_str().unwrap_or_default())
            ),
        ));
    }
    let outcomes = evaluate(&report, &doc.what_enters());
    findings.extend(outcomes.iter().filter_map(Outcome::finding));
    findings.extend(cross_check_outcomes_with_scenarios(
        &cases,
        &outcomes,
        &doc.scenarios,
    ));
    findings.extend(check_execution_hashes(&outcomes, &snapshot_before.tests));
    let staged_after = InputSnapshot::capture_staged(&exec_repo, repo, &doc)?;
    let repo_after = InputSnapshot::capture_source(repo, &doc)?;
    let mut drift = snapshot_before.drift(&staged_after);
    for item in snapshot_before.drift(&repo_after) {
        if !drift.contains(&item) {
            drift.push(item);
        }
    }
    drop(staged_exec);
    if !drift.is_empty() {
        findings.push(
            Finding::new(
                RED,
                format!(
                    "acceptance inputs changed during RED proof ({}); re-run `aperture dev spec lock`",
                    drift.join(", ")
                ),
            )
            .at(spec.lock()),
        );
    }
    if !findings.is_empty() {
        return Ok(LockResult {
            findings,
            lock: None,
            outcomes,
            product: described,
        });
    }
    let built = build(repo, &doc, &cases, base, snapshot_before)?;
    if check_only {
        match Lock::load(repo, spec)? {
            None => findings.push(
                Finding::new(
                    RED,
                    "the tests are RED, but no acceptance.lock is committed",
                )
                .at(spec.lock()),
            ),
            Some(committed) => {
                let base_ok = base_advance_allowed(repo, spec, &committed, &built.base);
                let differences = differences_with_base(&committed, &built, base_ok);
                if !differences.is_empty() {
                    findings.push(
                        Finding::new(
                            RED,
                            format!(
                                "acceptance.lock does not match the RED proof in {}; prove RED at the lock's base or run `aperture dev spec lock` again",
                                differences.join(", ")
                            ),
                        )
                        .at(spec.lock()),
                    );
                }
            }
        }
    } else {
        built.write(repo, spec)?;
    }
    Ok(LockResult {
        findings,
        lock: Some(built),
        outcomes,
        product: described,
    })
}

fn build(
    repo: &Repo,
    doc: &SpecDoc,
    cases: &[acceptance::TestCase],
    base: String,
    snapshot: InputSnapshot,
) -> Result<Lock> {
    let mut tests = Vec::new();
    for case in cases {
        let sha256 = snapshot.tests.get(&case.file).cloned().ok_or_else(|| {
            Error::new(format!(
                "{} was missing from the pre-run snapshot",
                case.file
            ))
        })?;
        tests.push(LockedTest {
            file: case.file.clone(),
            scenario: case.tags.first().cloned().unwrap_or_default(),
            sha256,
        });
    }
    let mut retires = Vec::new();
    for entry in &doc.supersedes {
        let target = repo.resolve(&entry.spec)?;
        if target == doc.dir {
            return Err(Error::new(format!(
                "Supersedes names {}, but spec {} cannot retire its own scenario",
                entry.key(),
                doc.dir.name
            )));
        }
        let target_cases = acceptance::cases(repo, &target)?;
        let retired = target_cases
            .iter()
            .find(|case| case.tags.contains(&entry.tag))
            .ok_or_else(|| {
                Error::new(format!(
                    "Supersedes names {}, which has no test to retire",
                    entry.key()
                ))
            })?;
        let sha256 = snapshot
            .retires
            .get(&retired.file)
            .cloned()
            .ok_or_else(|| {
                Error::new(format!(
                    "{} was missing from the pre-run snapshot",
                    retired.file
                ))
            })?;
        let replacement = entry
            .replaced_by
            .as_ref()
            .and_then(|tag| {
                cases
                    .iter()
                    .find(|case| case.tags.contains(tag))
                    .map(|case| case.file.clone())
            })
            .filter(|file| file != &retired.file)
            .ok_or_else(|| {
                Error::new(format!(
                    "Supersedes names {} without an active replacement test in {}",
                    entry.key(),
                    doc.dir.tests()
                ))
            })?;
        retires.push(Retired {
            scenario: format!("{} {}", target.slug, entry.tag),
            file: retired.file.clone(),
            sha256,
            replacement: Some(replacement),
        });
    }
    Ok(Lock {
        version: 1,
        spec: doc.dir.name.clone(),
        base,
        runner: snapshot.runner,
        harness: snapshot.harness,
        tests,
        retires,
        support: snapshot.support,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn report(steps: Value, status: &str) -> Value {
        json!({"suites": [{"title": "007-red/ac-1.spec.ts", "specs": [{
            "title": "@AC-1 x", "file": "007-red/ac-1.spec.ts",
            "tests": [{"results": [{"status": status, "errors": [], "steps": steps}]}]
        }]}]})
    }

    fn enters() -> Vec<String> {
        vec!["frob launch".to_owned()]
    }

    const EXPECT: &str = "Error: \u{1b}[2mexpect(\u{1b}[22mreceived).toBe(expected)";

    #[test]
    fn an_assertion_after_the_new_command_is_red() {
        let steps = json!([
            {"title": "Given a frob exists"},
            {"title": "When the developer runs \"frob launch\""},
            {"title": "Then the command exits with status 0", "error": {"message": EXPECT}}
        ]);
        let outcomes = evaluate(&report(steps, "failed"), &enters());
        assert_eq!(outcomes[0].verdict, Verdict::Red);
        assert_eq!(outcomes[0].file, "tests/acceptance/007-red/ac-1.spec.ts");
    }

    #[test]
    fn a_passing_test_is_not_red() {
        let outcomes = evaluate(&report(json!([]), "passed"), &enters());
        assert_eq!(outcomes[0].verdict, Verdict::Passed);
        assert!(outcomes[0].finding().unwrap().message.contains("passes"));
    }

    #[test]
    fn a_failure_before_anything_new_is_needed_names_the_step() {
        let steps = json!([
            {"title": "Given the stack is running", "error": {"message": EXPECT}}
        ]);
        let outcomes = evaluate(&report(steps, "failed"), &enters());
        assert_eq!(
            outcomes[0].verdict,
            Verdict::NeedsNothing {
                step: "Given the stack is running".into()
            }
        );
    }

    #[test]
    fn a_thrown_error_inside_a_then_is_not_an_assertion() {
        let steps = json!([
            {"title": "When the developer runs \"frob launch\""},
            {"title": "Then the frob is shown", "error": {"message": "TypeError: boom"}}
        ]);
        let outcomes = evaluate(&report(steps, "failed"), &enters());
        let finding = outcomes[0].finding().unwrap();
        assert!(finding.message.contains("not an assertion"), "{finding}");
        assert!(finding.message.contains("Then the frob is shown"));
    }

    #[test]
    fn a_failure_outside_marked_steps_is_not_red() {
        let report = json!({"suites": [{"specs": [{"title": "t", "file": "f.spec.ts",
            "tests": [{"results": [{"status": "timedOut", "errors": [{"message": "Test timeout of 30000ms exceeded."}],
            "steps": [{"title": "Before Hooks", "error": {"message": "x"}}]}]}]}]}]});
        let outcomes = evaluate(&report, &enters());
        assert!(matches!(outcomes[0].verdict, Verdict::OutsideSteps { .. }));
    }

    #[test]
    fn locator_timeouts_inside_expect_are_assertions() {
        assert!(is_assertion(
            "Error: Timed out 15000ms waiting for expect(locator).toContainText(expected)"
        ));
        assert!(is_assertion("Error: expect.poll(received)"));
        assert!(!is_assertion(
            "Error: page.goto: net::ERR_CONNECTION_REFUSED"
        ));
    }

    fn locked() -> Lock {
        Lock {
            version: 1,
            spec: "007-red".into(),
            base: "a".repeat(40),
            runner: "@playwright/test 1.65.2".into(),
            harness: [("tests/acceptance/_harness/steps.ts".into(), "1".into())].into(),
            tests: vec![LockedTest {
                file: "tests/acceptance/007-red/ac-1.spec.ts".into(),
                scenario: "@AC-1".into(),
                sha256: "2".into(),
            }],
            retires: Vec::new(),
            support: std::collections::BTreeMap::new(),
        }
    }

    #[test]
    fn an_identical_lock_has_no_differences() {
        assert!(differences(&locked(), &locked()).is_empty());
    }

    #[test]
    fn every_provenance_field_is_compared() {
        let committed = locked();
        let mut proven = locked();
        proven.version = 2;
        proven.spec = "008-other".into();
        proven.base = "b".repeat(40);
        proven.runner = "@playwright/test 1.66.0".into();
        let named: Vec<String> = differences(&committed, &proven)
            .into_iter()
            .map(|field| field.split(' ').next().unwrap().to_owned())
            .collect();
        assert_eq!(named, ["version", "spec", "base", "runner"]);
        let base = &differences(&committed, &proven)[2];
        assert!(
            base.contains(&"a".repeat(40)) && base.contains(&"b".repeat(40)),
            "{base}"
        );
    }

    #[test]
    fn content_fields_are_compared() {
        let committed = locked();
        let mut proven = locked();
        proven.tests[0].sha256 = "3".into();
        proven
            .harness
            .insert("tests/acceptance/_harness/cli.ts".into(), "4".into());
        proven
            .support
            .insert("tests/acceptance/007-red/checkout.ts".into(), "5".into());
        proven.retires.push(Retired {
            scenario: "good @AC-1".into(),
            file: "tests/acceptance/001-good/ac-1.spec.ts".into(),
            sha256: "6".into(),
            replacement: None,
        });
        let named: Vec<String> = differences(&committed, &proven)
            .into_iter()
            .map(|field| field.split(' ').next().unwrap().to_owned())
            .collect();
        assert_eq!(named, ["harness", "tests", "retires", "support"]);
    }

    fn git(dir: &Path, args: &[&str]) -> String {
        let mut all = vec![
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@localhost",
            "-c",
            "commit.gpgsign=false",
        ];
        all.extend_from_slice(args);
        git::run(dir, &all).unwrap().trim().to_owned()
    }

    #[test]
    fn the_product_is_the_base_commits_launcher_and_is_removed_afterwards() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        git(root, &["init", "--quiet", "--initial-branch=main"]);
        std::fs::write(root.join(LAUNCHER), "#!/bin/sh\necho base\n").unwrap();
        git(root, &["add", "--all"]);
        git(root, &["commit", "--quiet", "-m", "base"]);
        let base = git(root, &["rev-parse", "HEAD"]);
        std::fs::write(root.join(LAUNCHER), "#!/bin/sh\necho head\n").unwrap();
        git(root, &["commit", "--quiet", "-am", "head"]);
        let repo = Repo::new(root.to_path_buf(), None);
        let product = Product::at(&repo, &base).unwrap();
        let binary = product.binary();
        assert!(!binary.starts_with(root));
        assert_eq!(
            std::fs::read_to_string(&binary).unwrap(),
            "#!/bin/sh\necho base\n"
        );
        assert!(product.description(&base).contains("built from"));
        drop(product);
        assert!(!binary.exists());
        assert!(!git(root, &["worktree", "list"]).contains("aperture-red"));
    }

    #[test]
    fn a_base_without_a_launcher_runs_the_tests_with_no_product() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        git(root, &["init", "--quiet", "--initial-branch=main"]);
        std::fs::write(root.join("README.md"), "x\n").unwrap();
        git(root, &["add", "--all"]);
        git(root, &["commit", "--quiet", "-m", "base"]);
        let repo = Repo::new(root.to_path_buf(), None);
        let product = Product::at(&repo, "HEAD").unwrap();
        assert!(!product.binary().exists());
        assert!(product.description("HEAD").contains("no product"));
    }

    #[test]
    fn an_assertion_with_a_custom_message_is_still_an_assertion() {
        for valid in [
            "Error: aperture: unrecognized subcommand\n\nexpect(received).toBe(expected) // Object.is equality\n\nExpected: 0\nReceived: 2",
            "expect(received).toBe(expected) // Object.is equality\n\nExpected: \"ok\"\nReceived: \"TypeError: x is not a function\"",
            "expect(received).toBe(expected)\n\nExpected: \"ok\"\nReceived: \"Matcher error: from app\"",
            "Command output was wrong\nMatcher error: diagnostic from CLI\n\nexpect(received).toBe(expected) // Object.is equality\n\nExpected: \"expected\"\nReceived: \"actual\"",
            "Matcher error: custom\n\nexpect(received).toHaveLength(expected)\n\nExpected length: 5\nReceived length: 3",
            "expect(fake).toHaveLength(expected)\n\nMatcher error: fake from CLI\n\nexpect(received).toBe(expected) // Object.is equality\n\nExpected: \"expected\"\nReceived: \"actual\"",
            "expect(foo).bar is not a function\n\nexpect(received).toBe(expected) // Object.is equality\n\nExpected: \"expected\"\nReceived: \"actual\"",
            "Expected: 1\nMatcher error: from cli\n\nexpect(received).toBe(expected) // Object.is equality\n\nExpected: \"expected\"\nReceived: \"actual\"",
            "expect(received).toContain(expected) // indexOf\n\nExpected substring: \"missing\"\nReceived string:    \"line1\nexpect(fake).toHaveLength(expected)\n\nMatcher error: from app\"",
            "Error: Failed\nat step 3\nmore info\n\nexpect(received).toBe(expected) // Object.is equality\n\nExpected: \"expected\"\nReceived: \"actual\"",
            "Error: expect(fake).toHaveLength(expected)\n\nMatcher error: fake\n\nExpected: 1\nReceived: 2\n\nexpect(received).toBe(expected) // Object.is equality\n\nExpected: \"expected\"\nReceived: \"actual\"",
        ] {
            assert!(is_assertion(valid), "should accept: {valid}");
        }
        assert!(!is_assertion(
            "TypeError: Cannot read properties of undefined (reading '0')\n    at expect(file.ts:3)"
        ));
        assert!(!is_assertion(
            "Error: expect(fake).toBe(1)\n\nExpected: 1\nReceived: 2\n\nexpect(received).resolves.toBe()\n\nMatcher error: received value must be a promise or a function returning a promise\n\nReceived has type:  number\nReceived has value: 123"
        ));

        let custom_red = json!([
            {"title": "When the developer runs \"frob launch\""},
            {
                "title": "Then the output matches",
                "error": {"message": "Error: expect(fake).toHaveLength(expected)\n\nMatcher error: fake\n\nExpected: 1\nReceived: 2\n\nexpect(received).toBe(expected) // Object.is equality\n\nExpected: \"expected\"\nReceived: \"actual\"", "stack": "s1"},
                "expectSteps": [{
                    "title": "expect(fake).toHaveLength(expected)\n\nMatcher error: fake\n\nExpected: 1\nReceived: 2",
                    "message": "Error: expect(fake).toHaveLength(expected)\n\nMatcher error: fake\n\nExpected: 1\nReceived: 2\n\nexpect(received).toBe(expected) // Object.is equality\n\nExpected: \"expected\"\nReceived: \"actual\"",
                    "stack": "s1",
                    "innerTitle": "expect(fake).toHaveLength(expected)\n\nMatcher error: fake\n\nExpected: 1\nReceived: 2",
                    "innerMessage": "Error: expect(fake).toHaveLength(expected)\n\nMatcher error: fake\n\nExpected: 1\nReceived: 2\n\nexpect(received).toBe(expected) // Object.is equality\n\nExpected: \"expected\"\nReceived: \"actual\""
                }]
            }
        ]);
        assert_eq!(
            evaluate(&report(custom_red, "failed"), &enters())[0].verdict,
            Verdict::Red
        );

        let newline_valid = json!([
            {"title": "When the developer runs \"frob launch\""},
            {
                "title": "Then the output matches",
                "error": {"message": "Error: \nCLI output was unexpected\n\nexpect(received).toContain(expected) // indexOf\n\nExpected substring: \"frobnicated\"\nReceived string:    \"\"", "stack": "s3"},
                "expectSteps": [{
                    "title": "\nCLI output was unexpected",
                    "titles": ["\nCLI output was unexpected"],
                    "message": "Error: \nCLI output was unexpected\n\nexpect(received).toContain(expected) // indexOf\n\nExpected substring: \"frobnicated\"\nReceived string:    \"\"",
                    "stack": "s3"
                }]
            }
        ]);
        assert_eq!(
            evaluate(&report(newline_valid, "failed"), &enters())[0].verdict,
            Verdict::Red
        );

        let padded_valid = json!([
            {"title": "When the developer runs \"frob launch\""},
            {
                "title": "Then the output matches",
                "error": {"message": "Error:   result mismatch\n\nexpect(received).toBe(expected) // Object.is equality\n\nExpected: \"expected\"\nReceived: \"actual\"", "stack": "s2"},
                "expectSteps": [{
                    "title": "  result mismatch",
                    "message": "Error:   result mismatch\n\nexpect(received).toBe(expected) // Object.is equality\n\nExpected: \"expected\"\nReceived: \"actual\"",
                    "stack": "s2",
                    "innerTitle": "  result mismatch",
                    "innerMessage": "Error:   result mismatch\n\nexpect(received).toBe(expected) // Object.is equality\n\nExpected: \"expected\"\nReceived: \"actual\""
                }]
            }
        ]);
        assert_eq!(
            evaluate(&report(padded_valid, "failed"), &enters())[0].verdict,
            Verdict::Red
        );

        for (title, msg) in [
            (
                "  expect(fake).toBe(1)\n\nExpected: 1\nReceived: 2",
                "Error:   expect(fake).toBe(1)\n\nExpected: 1\nReceived: 2\n\nexpect(received).resolves.toBe()\n\nMatcher error: received value must be a promise or a function returning a promise",
            ),
            (
                "\u{1b}[31mexpect(fake).toBe(1)\u{1b}[39m\n\nExpected: 1\nReceived: 2",
                "Error: \u{1b}[31mexpect(fake).toBe(1)\u{1b}[39m\n\nExpected: 1\nReceived: 2\n\nexpect(received).resolves.toBe()\n\nMatcher error: received value must be a promise or a function returning a promise",
            ),
            (
                "\nexpect(received).toBe(expected)\n\nExpected: 0\nReceived: 2",
                "Error: \nexpect(received).toBe(expected)\n\nExpected: 0\nReceived: 2\n\nexpect(received).resolves.toBe()\n\nMatcher error: received value must be a promise or a function returning a promise",
            ),
            (
                "Expect \"toHaveText\"",
                "Error: expect(locator).toHaveText(expected) failed\n\nLocator: locator('h1')\nError: expected value must be a string or regular expression\nExpected has type:  number\nExpected has value: 42",
            ),
        ] {
            let steps = json!([
                {"title": "When the developer runs \"frob launch\""},
                {
                    "title": "Then invalid matcher",
                    "error": {"message": msg, "stack": "s"},
                    "expectSteps": [{
                        "title": title,
                        "message": msg,
                        "stack": "s",
                        "innerTitle": title,
                        "innerMessage": msg
                    }]
                }
            ]);
            assert!(
                matches!(
                    evaluate(&report(steps, "failed"), &enters())[0].verdict,
                    Verdict::NotAssertion { .. }
                ),
                "should reject: {msg}"
            );
        }

        let caught_then_throw = json!({"suites": [{"specs": [{
            "title": "@AC-1 x", "file": "007-red/ac-1.spec.ts",
            "tests": [{"results": [{
                "status": "failed",
                "errors": [{"message": "Error: fixture read failed", "stack": "throw-stack"}],
                "steps": [
                    {"title": "When the developer runs \"frob launch\"", "expectSteps": []},
                    {
                        "title": "Then it checks",
                        "error": {"message": "Error: fixture read failed", "stack": "throw-stack"},
                        "expectSteps": [{
                            "title": "Expect \"toBe\"",
                            "message": "Error: expect(received).toBe(expected)\n\nExpected: 1\nReceived: 2",
                            "stack": "caught-stack",
                            "innerTitle": "Expect \"toBe\"",
                            "innerMessage": "Error: expect(received).toBe(expected)\n\nExpected: 1\nReceived: 2"
                        }]
                    }
                ]
            }]}]
        }]}]});
        assert!(matches!(
            evaluate(&caught_then_throw, &enters())[0].verdict,
            Verdict::NotAssertion { .. }
        ));

        let multi_invalid_first = json!({"suites": [{"specs": [{
            "title": "@AC-1 x", "file": "007-red/ac-1.spec.ts",
            "tests": [{"results": [{
                "status": "failed",
                "errors": [
                    {"message": "Error: expect(received).toHaveLength(expected)\n\nMatcher error: expected value must be a non-negative integer", "stack": "bad-soft"},
                    {"message": "Error: expect(received).toBe(expected)\n\nExpected: \"ok\"\nReceived: \"\"", "stack": "good-hard"}
                ],
                "steps": [
                    {"title": "When the developer runs \"frob launch\"", "expectSteps": []},
                    {
                        "title": "Then it checks",
                        "error": {"message": "Error: expect(received).toBe(expected)\n\nExpected: \"ok\"\nReceived: \"\"", "stack": "good-hard"},
                        "expectSteps": [
                            {
                                "title": "Expect \"soft toHaveLength\"",
                                "message": "Error: expect(received).toHaveLength(expected)\n\nMatcher error: expected value must be a non-negative integer",
                                "stack": "bad-soft",
                                "innerTitle": "Expect \"soft toHaveLength\"",
                                "innerMessage": "Error: expect(received).toHaveLength(expected)\n\nMatcher error: expected value must be a non-negative integer"
                            },
                            {
                                "title": "Expect \"toBe\"",
                                "message": "Error: expect(received).toBe(expected)\n\nExpected: \"ok\"\nReceived: \"\"",
                                "stack": "good-hard",
                                "innerTitle": "Expect \"toBe\"",
                                "innerMessage": "Error: expect(received).toBe(expected)\n\nExpected: \"ok\"\nReceived: \"\""
                            }
                        ]
                    }
                ]
            }]}]
        }]}]});
        assert!(matches!(
            evaluate(&multi_invalid_first, &enters())[0].verdict,
            Verdict::NotAssertion { .. }
        ));

        let teardown_error = json!({"suites": [{"specs": [{
            "title": "@AC-1 x", "file": "007-red/ac-1.spec.ts",
            "tests": [{"results": [{
                "status": "failed",
                "errors": [
                    {"message": "Error: expect(received).toBe(expected)\n\nExpected: \"ok\"\nReceived: \"\"", "stack": "good-hard"},
                    {"message": "Error: cleanup failed", "stack": "hook-stack"}
                ],
                "steps": [
                    {"title": "When the developer runs \"frob launch\"", "expectSteps": []},
                    {
                        "title": "Then the output matches",
                        "error": {"message": "Error: expect(received).toBe(expected)\n\nExpected: \"ok\"\nReceived: \"\"", "stack": "good-hard"},
                        "expectSteps": [{
                            "title": "Expect \"toBe\"",
                            "message": "Error: expect(received).toBe(expected)\n\nExpected: \"ok\"\nReceived: \"\"",
                            "stack": "good-hard",
                            "innerTitle": "Expect \"toBe\"",
                            "innerMessage": "Error: expect(received).toBe(expected)\n\nExpected: \"ok\"\nReceived: \"\""
                        }]
                    }
                ]
            }]}]
        }]}]});
        assert!(matches!(
            evaluate(&teardown_error, &enters())[0].verdict,
            Verdict::OutsideSteps { .. }
        ));

        let caught_then_valid = json!({"suites": [{"specs": [{
            "title": "@AC-1 x", "file": "007-red/ac-1.spec.ts",
            "tests": [{"results": [{
                "status": "failed",
                "errors": [{"message": "Error: expect(received).toBe(expected)\n\nExpected: \"ok\"\nReceived: \"\"", "stack": "real-stack"}],
                "steps": [
                    {"title": "When the developer runs \"frob launch\"", "expectSteps": []},
                    {
                        "title": "Then the output matches",
                        "error": {"message": "Error: expect(received).toBe(expected)\n\nExpected: \"ok\"\nReceived: \"\"", "stack": "real-stack"},
                        "expectSteps": [
                            {
                                "title": "Expect \"toHaveLength\"",
                                "message": "Error: expect(received).toHaveLength(expected)\n\nMatcher error: expected value must be a non-negative integer",
                                "stack": "caught-stack",
                                "innerTitle": "Expect \"toHaveLength\"",
                                "innerMessage": "Error: expect(received).toHaveLength(expected)\n\nMatcher error: expected value must be a non-negative integer"
                            },
                            {
                                "title": "Expect \"toBe\"",
                                "message": "Error: expect(received).toBe(expected)\n\nExpected: \"ok\"\nReceived: \"\"",
                                "stack": "real-stack",
                                "innerTitle": "Expect \"toBe\"",
                                "innerMessage": "Error: expect(received).toBe(expected)\n\nExpected: \"ok\"\nReceived: \"\""
                            }
                        ]
                    }
                ]
            }]}]
        }]}]});
        assert_eq!(
            evaluate(&caught_then_valid, &enters())[0].verdict,
            Verdict::Red
        );
    }

    #[test]
    fn matcher_usage_and_configuration_errors_are_not_assertions() {
        for bad in [
            "expect(received).toHaveLength(expected)\n\nMatcher error: expected value must be a non-negative integer\n\nExpected has type:  number\nExpected has value: -1",
            "expect(fake).toBe(1)\n\nexpect(received).toHaveLength(expected)\n\nMatcher error: expected value must be a non-negative integer\n\nExpected has type:  number\nExpected has value: -1",
            "expect(received).toBeInstanceOf(expected)\n\nMatcher error: expected value must be a function",
            "expect(received).toBeDefined()\n\nMatcher error: this matcher must not have an expected argument",
            "expect(...).toHaveBeenCalled is not a function",
            "toBeVisible can be only used with Locator object, was called with 123",
            "`expect.poll()` accepts only function as a first argument",
        ] {
            assert!(!is_assertion(bad), "should reject: {bad}");
        }
        let steps = json!([
            {"title": "When the developer runs \"frob launch\""},
            {"title": "Then the output has length", "error": {"message": "expect(received).toHaveLength(expected)\n\nMatcher error: expected value must be a non-negative integer"}}
        ]);
        let outcomes = evaluate(&report(steps, "failed"), &enters());
        let finding = outcomes[0].finding().unwrap();
        assert!(finding.message.contains("Matcher error:"), "{finding}");
        assert!(finding.message.contains("not an assertion"), "{finding}");
    }

    #[test]
    fn isolated_lock_refuses_check_wrong_spec_wrong_base_and_missing_binary() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("quality")).unwrap();
        std::fs::write(root.join("quality/roles.yaml"), "version: 1\n").unwrap();
        std::fs::create_dir_all(root.join("specs/002-sign-in")).unwrap();
        std::fs::create_dir_all(root.join("specs/003-other")).unwrap();
        let base = "b".repeat(40);
        git(root, &["init", "--quiet", "--initial-branch=main"]);
        git(root, &["add", "--all"]);
        git(
            root,
            &[
                "commit",
                "--quiet",
                "-m",
                &format!("chore: export\n\nSpec: 002-sign-in\nBase: {base}\nProduct-Sha256: none"),
            ],
        );
        IsolatedMetadata {
            version: 1,
            role: "test-author".into(),
            spec: "002-sign-in".into(),
            base: base.clone(),
            product: None,
        }
        .write(root)
        .unwrap();
        let repo = Repo::new(root.to_path_buf(), None);
        let sign_in = SpecDir::parse("002-sign-in").unwrap();
        let other = SpecDir::parse("003-other").unwrap();

        let check_err = lock(&repo, &sign_in, None, true).unwrap_err().to_string();
        assert!(check_err.contains("--check"), "{check_err}");

        let spec_err = lock(&repo, &other, None, false).unwrap_err().to_string();
        assert!(spec_err.contains("002-sign-in"), "{spec_err}");

        let base_err = lock(&repo, &sign_in, Some(&"c".repeat(40)), false)
            .unwrap_err()
            .to_string();
        assert!(base_err.contains(&base), "{base_err}");

        let missing_err = lock(&repo, &sign_in, None, false).unwrap_err().to_string();
        assert!(missing_err.contains("--product"), "{missing_err}");
    }

    #[test]
    fn cross_check_outcomes_checks_both_directions_and_preserves_outline_rows() {
        let cases = vec![
            acceptance::TestCase {
                file: "tests/acceptance/001-good/ac-1.spec.ts".into(),
                title: "@AC-1 outline ${row}".into(),
                line: 2,
                tags: vec!["@AC-1".into()],
            },
            acceptance::TestCase {
                file: "tests/acceptance/001-good/ac-2.spec.ts".into(),
                title: "@AC-2 plain".into(),
                line: 2,
                tags: vec!["@AC-2".into()],
            },
            acceptance::TestCase {
                file: "tests/acceptance/001-good/ac-3.spec.ts".into(),
                title: "@AC-3 greeting ${}".into(),
                line: 4,
                tags: vec!["@AC-3".into()],
            },
        ];
        let outcomes = vec![
            Outcome {
                file: "tests/acceptance/001-good/ac-1.spec.ts".into(),
                title: "@AC-1 outline row-a".into(),
                line: Some(2),
                file_sha256_begin: None,
                file_sha256_end: None,
                verdict: Verdict::Red,
            },
            Outcome {
                file: "tests/acceptance/001-good/ac-1.spec.ts".into(),
                title: "@AC-1 outline row-b".into(),
                line: Some(2),
                file_sha256_begin: None,
                file_sha256_end: None,
                verdict: Verdict::Red,
            },
            Outcome {
                file: "tests/acceptance/001-good/ac-2.spec.ts".into(),
                title: "@AC-2 plain".into(),
                line: Some(2),
                file_sha256_begin: None,
                file_sha256_end: None,
                verdict: Verdict::Red,
            },
            Outcome {
                file: "tests/acceptance/001-good/ac-3.spec.ts".into(),
                title: "@AC-3 greeting Ada".into(),
                line: Some(4),
                file_sha256_begin: None,
                file_sha256_end: None,
                verdict: Verdict::Red,
            },
        ];
        assert!(cross_check_outcomes(&cases, &outcomes).is_empty());

        let aliased = vec![
            Outcome {
                file: "tests/acceptance/001-good/ac-1.spec.ts".into(),
                title: "@AC-1 other".into(),
                line: Some(10),
                file_sha256_begin: None,
                file_sha256_end: None,
                verdict: Verdict::Red,
            },
            outcomes[2].clone(),
            outcomes[3].clone(),
        ];
        let aliased_findings = cross_check_outcomes(&cases, &aliased);
        assert_eq!(aliased_findings.len(), 2, "{aliased_findings:?}");

        let mut with_extra = outcomes;
        with_extra.push(Outcome {
            file: "tests/acceptance/001-good/ac-2.spec.ts".into(),
            title: "@AC-9 undiscovered".into(),
            line: Some(9),
            file_sha256_begin: None,
            file_sha256_end: None,
            verdict: Verdict::Red,
        });
        let findings = cross_check_outcomes(&cases, &with_extra);
        assert_eq!(findings.len(), 1);
        assert!(
            findings[0].message.contains("was not discovered"),
            "{}",
            findings[0]
        );
    }

    #[test]
    fn snapshot_drift_detects_runner_and_file_changes() {
        let before = InputSnapshot {
            runner: "@playwright/test 1.65.2".into(),
            harness: [("tests/acceptance/_harness/steps.ts".into(), "h1".into())].into(),
            support: BTreeMap::new(),
            tests: [("tests/acceptance/007-red/ac-1.spec.ts".into(), "t1".into())].into(),
            retires: BTreeMap::new(),
            config: BTreeMap::new(),
            visible: BTreeMap::new(),
            docs: BTreeMap::new(),
        };
        assert!(before.drift(&before).is_empty());
        let mut after = before.clone();
        after.runner = "@playwright/test 1.66.0".into();
        after
            .tests
            .insert("tests/acceptance/007-red/ac-1.spec.ts".into(), "t2".into());
        let drift = before.drift(&after);
        assert_eq!(drift.len(), 2, "{drift:?}");
        assert!(drift[0].contains("runner"));
        assert!(drift[1].contains("ac-1.spec.ts"));
    }

    #[test]
    fn concurrent_product_worktrees_are_unique_private_and_clean_up_independently() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("README.md"), "base\n").unwrap();
        git::run(root, &["init", "--quiet", "--initial-branch=main"]).unwrap();
        git::run(root, &["add", "--all"]).unwrap();
        git::run(
            root,
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@localhost",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "--quiet",
                "-m",
                "init",
            ],
        )
        .unwrap();
        let head = git::resolve(root, "HEAD").unwrap();
        let repo = Repo::new(root.to_path_buf(), None);

        let first = Product::at(&repo, &head).unwrap();
        let second = Product::at(&repo, &head).unwrap();
        assert_ne!(first.parent, second.parent);
        assert_ne!(first.worktree, second.worktree);
        assert!(first.worktree.join("README.md").is_file());
        assert!(second.worktree.join("README.md").is_file());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&first.parent)
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o700);
        }
        let first_parent = first.parent.clone();
        let second_parent = second.parent.clone();
        drop(first);
        assert!(!first_parent.exists());
        assert!(second.worktree.join("README.md").is_file());
        drop(second);
        assert!(!second_parent.exists());
        let list = git::run(root, &["worktree", "list", "--porcelain"]).unwrap();
        assert_eq!(list.matches("worktree ").count(), 1, "{list}");
    }

    #[test]
    fn execution_hashes_require_both_begin_and_end_checkpoints() {
        let expected = BTreeMap::from([(
            "tests/acceptance/007-red/ac-1.spec.ts".to_owned(),
            "abc123".to_owned(),
        )]);
        let make = |begin: Option<&str>, end: Option<&str>| {
            vec![Outcome {
                file: "tests/acceptance/007-red/ac-1.spec.ts".into(),
                title: "@AC-1 x".into(),
                line: Some(1),
                file_sha256_begin: begin.map(str::to_owned),
                file_sha256_end: end.map(str::to_owned),
                verdict: Verdict::Red,
            }]
        };
        assert!(
            check_execution_hashes(&make(Some("abc123"), Some("abc123")), &expected).is_empty()
        );

        let missing_begin = check_execution_hashes(&make(None, Some("abc123")), &expected);
        assert_eq!(missing_begin.len(), 1);
        assert!(
            missing_begin[0].message.contains("missing"),
            "{}",
            missing_begin[0]
        );
        assert!(
            missing_begin[0].message.contains("begin"),
            "{}",
            missing_begin[0]
        );

        let missing_end = check_execution_hashes(&make(Some("abc123"), None), &expected);
        assert_eq!(missing_end.len(), 1);
        assert!(
            missing_end[0].message.contains("missing"),
            "{}",
            missing_end[0]
        );
        assert!(missing_end[0].message.contains("end"), "{}", missing_end[0]);

        let mismatched = check_execution_hashes(&make(Some("abc123"), Some("deadbeef")), &expected);
        assert_eq!(mismatched.len(), 1);
        assert!(
            mismatched[0].message.contains("differed"),
            "{}",
            mismatched[0]
        );
    }

    #[test]
    fn validate_run_status_rejects_interrupted_and_timedout_runs() {
        assert!(validate_run_status(&json!({"status": "failed"})).is_ok());
        assert!(validate_run_status(&json!({"status": "passed"})).is_ok());
        let interrupted = validate_run_status(&json!({"status": "interrupted"}))
            .unwrap_err()
            .to_string();
        assert!(interrupted.contains("interrupted"), "{interrupted}");
        let timedout = validate_run_status(&json!({"status": "timedout"}))
            .unwrap_err()
            .to_string();
        assert!(timedout.contains("timedout"), "{timedout}");
        assert!(validate_run_status(&json!({"status": null})).is_err());
        assert!(validate_run_status(&json!({})).is_err());
    }

    #[test]
    fn failing_step_must_depend_on_planned_behavior_in_both_verdict_paths() {
        let unrelated_fallback = json!([
            {"title": "Given a checkout"},
            {"title": "When the developer runs \"frob launch\""},
            {"title": "Then the fixture file exists", "error": {"message": EXPECT}}
        ]);
        assert!(matches!(
            evaluate(&report(unrelated_fallback, "failed"), &enters())[0].verdict,
            Verdict::NeedsNothing { .. }
        ));

        let unrelated_structured = json!({"suites": [{"specs": [{
            "title": "@AC-1 x", "file": "007-red/ac-1.spec.ts",
            "tests": [{"results": [{
                "status": "failed",
                "errors": [{"message": EXPECT, "stack": "s1"}],
                "steps": [
                    {"title": "Given a checkout", "expectSteps": []},
                    {"title": "When the developer runs \"frob launch\"", "expectSteps": []},
                    {
                        "title": "Then the fixture file exists",
                        "error": {"message": EXPECT, "stack": "s1"},
                        "expectSteps": [{"title": "Expect \"toBe\"", "message": EXPECT, "stack": "s1"}]
                    }
                ]
            }]}]
        }]}]});
        assert!(matches!(
            evaluate(&unrelated_structured, &enters())[0].verdict,
            Verdict::NeedsNothing { .. }
        ));

        for unrelated_title in [
            "Then the fixture status is ready",
            "Then the fixture output is empty",
            "Then the fixture response is ok",
            "Then \"the output\" is ready",
            "Then the status of the fixture is ready",
            "Then the output of the fixture is ready",
            "Then the command fixture is ready",
        ] {
            let fallback = json!([
                {"title": "Given a checkout"},
                {"title": "When the developer runs \"frob launch\""},
                {"title": unrelated_title, "error": {"message": EXPECT}}
            ]);
            assert!(
                matches!(
                    evaluate(&report(fallback, "failed"), &enters())[0].verdict,
                    Verdict::NeedsNothing { .. }
                ),
                "fallback path should reject unrelated step: {unrelated_title}"
            );

            let structured = json!({"suites": [{"specs": [{
                "title": "@AC-1 x", "file": "007-red/ac-1.spec.ts",
                "tests": [{"results": [{
                    "status": "failed",
                    "errors": [{"message": EXPECT, "stack": "s1"}],
                    "steps": [
                        {"title": "Given a checkout", "expectSteps": []},
                        {"title": "When the developer runs \"frob launch\"", "expectSteps": []},
                        {
                            "title": unrelated_title,
                            "error": {"message": EXPECT, "stack": "s1"},
                            "expectSteps": [{"title": "Expect \"toBe\"", "message": EXPECT, "stack": "s1"}]
                        }
                    ]
                }]}]
            }]}]});
            assert!(
                matches!(
                    evaluate(&structured, &enters())[0].verdict,
                    Verdict::NeedsNothing { .. }
                ),
                "structured path should reject unrelated step: {unrelated_title}"
            );
        }

        let given_match_later_when_fails = json!([
            {"title": "Given \"frob launch\" is prepared"},
            {"title": "When the developer runs \"git status\"", "error": {"message": EXPECT}}
        ]);
        assert!(matches!(
            evaluate(&report(given_match_later_when_fails, "failed"), &enters())[0].verdict,
            Verdict::NeedsNothing { .. }
        ));

        for outcome_title in [
            "Then the output says \"frobnicated\"",
            "Then the command exits with 0",
            "Then it prints \"frobnicated\"",
            "Then the response is 200",
        ] {
            let output_then = json!([
                {"title": "Given a checkout"},
                {"title": "When the developer runs \"frob launch\""},
                {"title": outcome_title, "error": {"message": EXPECT}}
            ]);
            assert_eq!(
                evaluate(&report(output_then, "failed"), &enters())[0].verdict,
                Verdict::Red,
                "outcome step should be accepted: {outcome_title}"
            );
        }
    }

    #[test]
    fn separate_when_does_not_inherit_earlier_planned_when() {
        let separate_when_fallback = json!([
            {"title": "Given a checkout"},
            {"title": "When the developer runs \"frob launch\""},
            {"title": "When the developer runs \"git status\""},
            {"title": "Then the command exits with status 0", "error": {"message": EXPECT}}
        ]);
        assert_eq!(
            evaluate(&report(separate_when_fallback, "failed"), &enters())[0].verdict,
            Verdict::NeedsNothing {
                step: "Then the command exits with status 0".into()
            }
        );

        let separate_when_with_and = json!([
            {"title": "Given a checkout"},
            {"title": "When the developer runs \"frob launch\""},
            {"title": "When the developer runs \"git status\""},
            {"title": "And passes \"--short\""},
            {"title": "Then the exit code is 0", "error": {"message": EXPECT}}
        ]);
        assert_eq!(
            evaluate(&report(separate_when_with_and, "failed"), &enters())[0].verdict,
            Verdict::NeedsNothing {
                step: "Then the exit code is 0".into()
            }
        );

        let separate_when_structured = json!({"suites": [{"specs": [{
            "title": "@AC-1 x", "file": "007-red/ac-1.spec.ts",
            "tests": [{"results": [{
                "status": "failed",
                "errors": [{"message": EXPECT, "stack": "s1"}],
                "steps": [
                    {"title": "When the developer runs \"frob launch\"", "expectSteps": []},
                    {"title": "When the developer runs \"git status\"", "expectSteps": []},
                    {
                        "title": "Then the command exits with status 0",
                        "error": {"message": EXPECT, "stack": "s1"},
                        "expectSteps": [{"title": "Expect \"toBe\"", "message": EXPECT, "stack": "s1"}]
                    }
                ]
            }]}]
        }]}]});
        assert_eq!(
            evaluate(&separate_when_structured, &enters())[0].verdict,
            Verdict::NeedsNothing {
                step: "Then the command exits with status 0".into()
            }
        );

        let same_when_group = json!([
            {"title": "Given a checkout"},
            {"title": "When the developer runs \"frob launch\""},
            {"title": "And passes \"--verbose\""},
            {"title": "But does not pass \"--quiet\""},
            {"title": "Then the output says \"frobnicated\"", "error": {"message": EXPECT}}
        ]);
        assert_eq!(
            evaluate(&report(same_when_group, "failed"), &enters())[0].verdict,
            Verdict::Red
        );

        let planned_in_and_step = json!([
            {"title": "Given a checkout"},
            {"title": "When the developer runs \"git status\""},
            {"title": "And runs \"frob launch\""},
            {"title": "Then the output says \"frobnicated\"", "error": {"message": EXPECT}}
        ]);
        assert_eq!(
            evaluate(&report(planned_in_and_step, "failed"), &enters())[0].verdict,
            Verdict::Red
        );
    }

    #[test]
    fn structured_observation_flag_overrides_title_vocabulary_and_preserves_guards() {
        let make = |steps: Value| {
            json!({"suites": [{"specs": [{
                "title": "@AC-1 x", "file": "007-red/ac-1.spec.ts",
                "tests": [{"results": [{
                    "status": "failed",
                    "errors": [{"message": EXPECT, "stack": "s1"}],
                    "steps": steps
                }]}]
            }]}]})
        };

        let arbitrary_wording = make(json!([
            {"title": "Given a checkout", "expectSteps": []},
            {"title": "When the developer runs \"frob launch\"", "expectSteps": []},
            {
                "title": "Then the greeting is shown",
                "error": {"message": EXPECT, "stack": "s1"},
                "expectSteps": [{
                    "title": "Expect \"toContain\"",
                    "message": EXPECT,
                    "stack": "s1",
                    "observesNearestWhen": true
                }]
            }
        ]));
        assert_eq!(
            evaluate(&arbitrary_wording, &enters())[0].verdict,
            Verdict::Red
        );

        let unrelated_despite_title = make(json!([
            {"title": "Given a checkout", "expectSteps": []},
            {"title": "When the developer runs \"frob launch\"", "expectSteps": []},
            {
                "title": "Then the output matches",
                "error": {"message": EXPECT, "stack": "s1"},
                "expectSteps": [{
                    "title": "Expect \"toBe\"",
                    "message": EXPECT,
                    "stack": "s1",
                    "observesNearestWhen": false
                }]
            }
        ]));
        assert_eq!(
            evaluate(&unrelated_despite_title, &enters())[0].verdict,
            Verdict::NeedsNothing {
                step: "Then the output matches".into()
            }
        );

        let separate_when_observed = make(json!([
            {"title": "When the developer runs \"frob launch\"", "expectSteps": []},
            {"title": "When the developer runs \"git status\"", "expectSteps": []},
            {
                "title": "Then the greeting is shown",
                "error": {"message": EXPECT, "stack": "s1"},
                "expectSteps": [{
                    "title": "Expect \"toContain\"",
                    "message": EXPECT,
                    "stack": "s1",
                    "observesNearestWhen": true
                }]
            }
        ]));
        assert_eq!(
            evaluate(&separate_when_observed, &enters())[0].verdict,
            Verdict::NeedsNothing {
                step: "Then the greeting is shown".into()
            }
        );

        let direct_planned_when = make(json!([
            {"title": "Given a checkout", "expectSteps": []},
            {
                "title": "When the developer runs \"frob launch\"",
                "error": {"message": EXPECT, "stack": "s1"},
                "expectSteps": [{
                    "title": "Expect \"toContain\"",
                    "message": EXPECT,
                    "stack": "s1",
                    "observesNearestWhen": false
                }]
            }
        ]));
        assert_eq!(
            evaluate(&direct_planned_when, &enters())[0].verdict,
            Verdict::Red
        );

        for title in [
            "Then the fixture status is ready for \"frob launch\"",
            "And the fixture status is ready for \"frob launch\"",
            "But the fixture status is ready for \"frob launch\"",
        ] {
            let mut steps = vec![
                json!({"title": "Given a checkout", "expectSteps": []}),
                json!({"title": "When the developer runs \"frob launch\"", "expectSteps": []}),
            ];
            if !title.starts_with("Then ") {
                steps.push(
                    json!({"title": "Then the command exits with status 0", "expectSteps": []}),
                );
            }
            steps.push(json!({
                "title": title,
                "error": {"message": EXPECT, "stack": "s1"},
                "expectSteps": [{
                    "title": "Expect \"toBe\"",
                    "message": EXPECT,
                    "stack": "s1",
                    "observesNearestWhen": false
                }]
            }));
            assert_eq!(
                evaluate(&make(Value::Array(steps)), &enters())[0].verdict,
                Verdict::NeedsNothing { step: title.into() },
                "structured Then-phase step mentioning planned command must still observe it: {title}"
            );

            let mut fallback_steps = vec![
                json!({"title": "Given a checkout"}),
                json!({"title": "When the developer runs \"frob launch\""}),
            ];
            if !title.starts_with("Then ") {
                fallback_steps.push(json!({"title": "Then the command exits with status 0"}));
            }
            fallback_steps.push(json!({"title": title, "error": {"message": EXPECT}}));
            assert_eq!(
                evaluate(&report(Value::Array(fallback_steps), "failed"), &enters())[0].verdict,
                Verdict::NeedsNothing { step: title.into() },
                "fallback Then-phase step mentioning planned command must still observe it: {title}"
            );
        }
    }

    #[test]
    fn snapshot_drift_detects_config_and_spec_document_changes() {
        let before = InputSnapshot {
            runner: "@playwright/test 1.65.2".into(),
            harness: BTreeMap::new(),
            support: BTreeMap::new(),
            tests: BTreeMap::new(),
            retires: BTreeMap::new(),
            config: [
                ("tests/acceptance/playwright.config.ts".into(), "c1".into()),
                ("tests/acceptance/package.json".into(), "p1".into()),
            ]
            .into(),
            visible: BTreeMap::new(),
            docs: [
                ("specs/007-red/spec.md".into(), "s1".into()),
                ("specs/007-red/plan.md".into(), "pl1".into()),
            ]
            .into(),
        };
        let mut after = before.clone();
        after
            .config
            .insert("tests/acceptance/playwright.config.ts".into(), "c2".into());
        after
            .docs
            .insert("specs/007-red/plan.md".into(), "pl2".into());
        let drift = before.drift(&after);
        assert_eq!(drift.len(), 2, "{drift:?}");
        assert!(
            drift
                .iter()
                .any(|item| item.contains("playwright.config.ts"))
        );
        assert!(drift.iter().any(|item| item.contains("plan.md")));
    }

    #[test]
    fn check_selects_trusted_historical_pre_feature_product_and_rejects_untrusted_shift() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        git(root, &["init", "--quiet", "--initial-branch=main"]);
        std::fs::write(root.join("README.md"), "v1\n").unwrap();
        git(root, &["add", "--all"]);
        git(root, &["commit", "--quiet", "-m", "pre-feature"]);
        let pre_feature = git(root, &["rev-parse", "HEAD"]);

        let spec = SpecDir::parse("002-sign-in").unwrap();
        std::fs::create_dir_all(root.join(spec.dir())).unwrap();
        let lock_on_base = Lock {
            version: 1,
            spec: spec.name.clone(),
            base: pre_feature.clone(),
            runner: "@playwright/test 1.65.2".into(),
            harness: BTreeMap::new(),
            tests: Vec::new(),
            retires: Vec::new(),
            support: BTreeMap::new(),
        };
        std::fs::write(
            root.join(spec.lock()),
            serde_json::to_string_pretty(&lock_on_base).unwrap(),
        )
        .unwrap();
        git(root, &["add", "--all"]);
        git(root, &["commit", "--quiet", "-m", "deliver spec"]);
        let delivered_base = git(root, &["rev-parse", "HEAD"]);

        let repo = Repo::new(root.to_path_buf(), None);
        let first_lock_spec = SpecDir::parse("003-new").unwrap();
        assert_eq!(
            select_product_base(&repo, &first_lock_spec, &delivered_base, false).unwrap(),
            delivered_base
        );
        assert_eq!(
            select_product_base(&repo, &first_lock_spec, &delivered_base, true).unwrap(),
            delivered_base
        );

        let chosen = select_product_base(&repo, &spec, &delivered_base, true).unwrap();
        assert_eq!(chosen, pre_feature);
        assert_eq!(
            select_product_base(&repo, &spec, &delivered_base, false).unwrap(),
            pre_feature
        );

        std::fs::write(root.join(spec.lock()), "{\"version\": 1,").unwrap();
        assert_eq!(
            select_product_base(&repo, &spec, &delivered_base, false).unwrap(),
            pre_feature
        );
        let malformed_err = select_product_base(&repo, &spec, &delivered_base, true)
            .unwrap_err()
            .to_string();
        assert!(malformed_err.contains(&spec.lock()), "{malformed_err}");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let lock_path = root.join(spec.lock());
            std::fs::set_permissions(&lock_path, std::fs::Permissions::from_mode(0o000)).unwrap();
            let unreadable = std::fs::read_to_string(&lock_path).is_err();
            let io_result = select_product_base(&repo, &spec, &delivered_base, false);
            std::fs::set_permissions(&lock_path, std::fs::Permissions::from_mode(0o600)).unwrap();
            if unreadable {
                assert!(io_result.is_err());
            }
        }

        let shifted = Lock {
            base: delivered_base.clone(),
            ..lock_on_base
        };
        std::fs::write(
            root.join(spec.lock()),
            serde_json::to_string_pretty(&shifted).unwrap(),
        )
        .unwrap();
        for check_only in [false, true] {
            let err = select_product_base(&repo, &spec, &delivered_base, check_only)
                .unwrap_err()
                .to_string();
            assert!(err.contains("base"), "{err}");
        }
    }

    #[test]
    fn proof_compose_isolates_project_and_port_without_touching_docker() {
        let first = ProofCompose::new(None, false).unwrap();
        let second = ProofCompose::new(None, false).unwrap();
        assert_ne!(first.project, second.project);
        assert!(first.project.starts_with("aperture-red-"));
        assert_ne!(first.project, "aperture");
        assert_ne!(first.edge_port, 8080);

        let mut command = Command::new("node");
        first.apply(&mut command);
        let envs: BTreeMap<String, String> = command
            .get_envs()
            .filter_map(|(key, value)| {
                Some((
                    key.to_string_lossy().into_owned(),
                    value?.to_string_lossy().into_owned(),
                ))
            })
            .collect();
        assert_eq!(
            envs.get("COMPOSE_PROJECT_NAME").map(String::as_str),
            Some(first.project.as_str())
        );
        assert_eq!(
            envs.get("ACCEPTANCE_COMPOSE_PROJECT").map(String::as_str),
            Some(first.project.as_str())
        );
        assert_eq!(
            envs.get("ACCEPTANCE_EDGE_PORT").map(String::as_str),
            Some(first.edge_port.to_string().as_str())
        );

        first
            .cleanup_with(Path::new("/nonexistent/aperture-missing-docker"))
            .unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn proof_compose_cleanup_tears_down_labeled_network_or_volume_only_for_generated_project() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let make_fake_docker = |name: &str, body: &str| -> (PathBuf, PathBuf) {
            let log = dir.path().join(format!("{name}.log"));
            let script = dir.path().join(format!("{name}.sh"));
            let content = format!(
                "#!/bin/sh\nprintf '%s|%s|%s\\n' \"$*\" \"$COMPOSE_PROJECT_NAME\" \"$APERTURE_EDGE_PORT\" >> '{}'\n{body}\n",
                log.display()
            );
            std::fs::write(&script, content).unwrap();
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
            (script, log)
        };

        let generated = ProofCompose::new(None, false).unwrap();

        let (net_docker, net_log) =
            make_fake_docker("net", "if [ \"$1\" = \"network\" ]; then echo net-1; fi");
        generated.cleanup_with(&net_docker).unwrap();
        let net_calls = std::fs::read_to_string(&net_log).unwrap();
        assert!(
            net_calls.contains(&format!(
                "compose -p {} down --volumes --remove-orphans|{}|{}",
                generated.project, generated.project, generated.edge_port
            )),
            "{net_calls}"
        );

        let (vol_docker, vol_log) =
            make_fake_docker("vol", "if [ \"$1\" = \"volume\" ]; then echo vol-1; fi");
        generated.cleanup_with(&vol_docker).unwrap();
        let vol_calls = std::fs::read_to_string(&vol_log).unwrap();
        assert!(
            vol_calls.contains(&format!(
                "compose -p {} down --volumes --remove-orphans",
                generated.project
            )),
            "{vol_calls}"
        );

        let (empty_docker, empty_log) = make_fake_docker("empty", ":");
        generated.cleanup_with(&empty_docker).unwrap();
        let empty_calls = std::fs::read_to_string(&empty_log).unwrap();
        assert!(!empty_calls.contains("compose "), "{empty_calls}");

        let existing = ProofCompose {
            project: "aperture".to_owned(),
            edge_port: generated.edge_port,
            compose_file: None,
            env_file: None,
            cleanup_on_drop: false,
            docker_available_before: true,
            docker_before_timed_out: false,
        };
        let (guard_docker, guard_log) = make_fake_docker("guard", "echo unexpected");
        existing.cleanup_with(&guard_docker).unwrap();
        assert!(!guard_log.exists());

        let worktree = dir.path().join("product");
        let compose_file = worktree.join("deploy/compose/compose.yaml");
        let env_file = worktree.join("deploy/config/.env");
        std::fs::create_dir_all(compose_file.parent().unwrap()).unwrap();
        std::fs::write(&compose_file, "services: {}\n").unwrap();
        let with_env = ProofCompose::new(Some(&worktree), false).unwrap();
        std::fs::create_dir_all(env_file.parent().unwrap()).unwrap();
        let secret = "super-secret-postgres-password";
        std::fs::write(&env_file, format!("POSTGRES_PASSWORD={secret}\n")).unwrap();

        let (env_docker, env_log) =
            make_fake_docker("env", "if [ \"$1\" = \"ps\" ]; then echo ctr-1; fi");
        with_env.cleanup_with(&env_docker).unwrap();
        let env_calls = std::fs::read_to_string(&env_log).unwrap();
        assert!(
            env_calls.contains(&format!(
                "compose -f {} --env-file {} -p {} down --volumes --remove-orphans",
                compose_file.display(),
                env_file.display(),
                with_env.project
            )),
            "{env_calls}"
        );

        let (fail_docker, _) = make_fake_docker(
            "fail",
            "if [ \"$1\" = \"ps\" ]; then echo ctr-1; elif [ \"$1\" = \"compose\" ]; then exit 1; fi",
        );
        let err = with_env.cleanup_with(&fail_docker).unwrap_err().to_string();
        assert!(err.contains(&with_env.project), "{err}");
        assert!(!err.contains(secret), "{err}");
    }

    #[cfg(unix)]
    #[test]
    fn proof_compose_reports_probe_failure_only_when_docker_was_available_before() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let make_fake_docker = |name: &str, body: &str| -> PathBuf {
            let script = dir.path().join(format!("{name}.sh"));
            std::fs::write(&script, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
            script
        };

        let ok_empty = make_fake_docker("ok-empty", "exit 0");
        let daemon_down = make_fake_docker("daemon-down", "exit 1");
        let missing = Path::new("/nonexistent/aperture-missing-docker");

        let mut available_before = ProofCompose::new(None, false).unwrap();
        available_before.record_before_probe(&ok_empty);
        assert!(available_before.docker_available_before);
        available_before.cleanup_with(&ok_empty).unwrap();

        let err = available_before
            .cleanup_with(&daemon_down)
            .unwrap_err()
            .to_string();
        assert!(err.contains(&available_before.project), "{err}");

        let missing_err = available_before
            .cleanup_with(missing)
            .unwrap_err()
            .to_string();
        assert!(
            missing_err.contains(&available_before.project),
            "{missing_err}"
        );

        let mut unavailable_before = ProofCompose::new(None, false).unwrap();
        unavailable_before.record_before_probe(&daemon_down);
        assert!(!unavailable_before.docker_available_before);
        unavailable_before.cleanup_with(&daemon_down).unwrap();
        unavailable_before.cleanup_with(missing).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn proof_compose_continues_probing_after_partial_query_failure() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let make_fake_docker = |name: &str, body: &str| -> (PathBuf, PathBuf) {
            let log = dir.path().join(format!("{name}.log"));
            let script = dir.path().join(format!("{name}.sh"));
            let content = format!(
                "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\n{body}\n",
                log.display()
            );
            std::fs::write(&script, content).unwrap();
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
            (script, log)
        };

        let (ok_empty, _) = make_fake_docker("ok-empty", "exit 0");
        let (ps_fails_net_found, net_log) = make_fake_docker(
            "ps-fails-net-found",
            "if [ \"$1\" = \"ps\" ]; then exit 1; elif [ \"$1\" = \"network\" ]; then echo net-1; fi",
        );
        let (ps_fails_rest_empty, empty_log) = make_fake_docker(
            "ps-fails-rest-empty",
            "if [ \"$1\" = \"ps\" ]; then exit 1; fi",
        );

        let mut proof = ProofCompose::new(None, false).unwrap();
        proof.record_before_probe(&ok_empty);
        assert!(proof.docker_available_before);

        proof.cleanup_with(&ps_fails_net_found).unwrap();
        let net_calls = std::fs::read_to_string(&net_log).unwrap();
        assert!(
            net_calls.contains(&format!(
                "compose -p {} down --volumes --remove-orphans",
                proof.project
            )),
            "{net_calls}"
        );

        let err = proof
            .cleanup_with(&ps_fails_rest_empty)
            .unwrap_err()
            .to_string();
        assert!(err.contains(&proof.project), "{err}");
        let empty_calls = std::fs::read_to_string(&empty_log).unwrap();
        assert!(!empty_calls.contains("compose "), "{empty_calls}");
    }

    #[cfg(unix)]
    #[test]
    fn proof_compose_bounds_stalled_probe_and_keeps_timeout_distinct_from_absence() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let make_fake_docker = |name: &str, body: &str| -> PathBuf {
            let script = dir.path().join(format!("{name}.sh"));
            std::fs::write(&script, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
            script
        };

        let stalled = make_fake_docker("stalled", "sleep 5");
        let daemon_down = make_fake_docker("daemon-down", "exit 1");
        let ok_empty = make_fake_docker("ok-empty", "exit 0");

        let mut timed_out_before = ProofCompose::new(None, false).unwrap();
        let started = Instant::now();
        timed_out_before.record_before_probe_with_timeout(&stalled, Duration::from_millis(150));
        assert!(started.elapsed() < Duration::from_secs(2));
        assert!(!timed_out_before.docker_available_before);
        assert!(timed_out_before.docker_before_timed_out);

        let err = timed_out_before
            .cleanup_with_timeout(&daemon_down, Duration::from_millis(500))
            .unwrap_err()
            .to_string();
        assert!(err.contains(&timed_out_before.project), "{err}");

        let timeout_err = timed_out_before
            .cleanup_with_timeout(&stalled, Duration::from_millis(150))
            .unwrap_err()
            .to_string();
        assert!(timeout_err.contains("timed out"), "{timeout_err}");
        assert!(
            timeout_err.contains(&timed_out_before.project),
            "{timeout_err}"
        );
        timed_out_before
            .cleanup_with_timeout(&ok_empty, Duration::from_millis(500))
            .unwrap();

        let mut absent_before = ProofCompose::new(None, false).unwrap();
        absent_before.record_before_probe_with_timeout(&daemon_down, Duration::from_millis(500));
        assert!(!absent_before.docker_available_before);
        assert!(!absent_before.docker_before_timed_out);
        absent_before
            .cleanup_with_timeout(&daemon_down, Duration::from_millis(500))
            .unwrap();
        let err = absent_before
            .cleanup_with_timeout(&stalled, Duration::from_millis(150))
            .unwrap_err()
            .to_string();
        assert!(err.contains("timed out"), "{err}");
    }

    #[test]
    fn cross_check_outcomes_enforces_declared_outline_row_cardinality() {
        let scenarios = vec![
            crate::scenarios::Scenario {
                title: "outline".into(),
                line: 1,
                tags: vec!["@AC-1".into()],
                outline: true,
                examples: 2,
                steps: vec![],
            },
            crate::scenarios::Scenario {
                title: "plain".into(),
                line: 10,
                tags: vec!["@AC-2".into()],
                outline: false,
                examples: 0,
                steps: vec![],
            },
        ];
        let cases = vec![
            acceptance::TestCase {
                file: "tests/acceptance/001-good/ac-1.spec.ts".into(),
                title: "@AC-1 row ${row}".into(),
                line: 2,
                tags: vec!["@AC-1".into()],
            },
            acceptance::TestCase {
                file: "tests/acceptance/001-good/ac-2.spec.ts".into(),
                title: "@AC-2 plain".into(),
                line: 2,
                tags: vec!["@AC-2".into()],
            },
        ];
        let row1 = Outcome {
            file: "tests/acceptance/001-good/ac-1.spec.ts".into(),
            title: "@AC-1 row 1".into(),
            line: Some(2),
            file_sha256_begin: None,
            file_sha256_end: None,
            verdict: Verdict::Red,
        };
        let row2 = Outcome {
            file: "tests/acceptance/001-good/ac-1.spec.ts".into(),
            title: "@AC-1 row 2".into(),
            line: Some(2),
            file_sha256_begin: None,
            file_sha256_end: None,
            verdict: Verdict::Red,
        };
        let row3 = Outcome {
            file: "tests/acceptance/001-good/ac-1.spec.ts".into(),
            title: "@AC-1 row 3".into(),
            line: Some(2),
            file_sha256_begin: None,
            file_sha256_end: None,
            verdict: Verdict::Red,
        };
        let plain = Outcome {
            file: "tests/acceptance/001-good/ac-2.spec.ts".into(),
            title: "@AC-2 plain".into(),
            line: Some(2),
            file_sha256_begin: None,
            file_sha256_end: None,
            verdict: Verdict::Red,
        };

        assert!(
            cross_check_outcomes_with_scenarios(
                &cases,
                &[row1.clone(), row2.clone(), plain.clone()],
                &scenarios,
            )
            .is_empty()
        );

        let duplicate_row1_missing_row2 = cross_check_outcomes_with_scenarios(
            &cases,
            &[row1.clone(), row1.clone(), plain.clone()],
            &scenarios,
        );
        assert_eq!(
            duplicate_row1_missing_row2.len(),
            2,
            "{duplicate_row1_missing_row2:?}"
        );
        assert!(
            duplicate_row1_missing_row2
                .iter()
                .any(|f| f.message.contains("duplicate outline row(s): row 1")),
            "{duplicate_row1_missing_row2:?}"
        );
        assert!(
            duplicate_row1_missing_row2
                .iter()
                .any(|f| f.message.contains("missing outline row(s): row 2")),
            "{duplicate_row1_missing_row2:?}"
        );

        let missing_row =
            cross_check_outcomes_with_scenarios(&cases, &[row1.clone(), plain.clone()], &scenarios);
        assert_eq!(missing_row.len(), 1, "{missing_row:?}");
        assert!(
            missing_row[0]
                .message
                .contains("missing outline row(s): row 2"),
            "{}",
            missing_row[0]
        );

        let extra_row = cross_check_outcomes_with_scenarios(
            &cases,
            &[row1.clone(), row2.clone(), row3, plain.clone()],
            &scenarios,
        );
        assert_eq!(extra_row.len(), 1, "{extra_row:?}");
        assert!(
            extra_row[0]
                .message
                .contains("unknown outline row(s): row 3"),
            "{}",
            extra_row[0]
        );

        let duplicate_plain = cross_check_outcomes_with_scenarios(
            &cases,
            &[row1, row2, plain.clone(), plain],
            &scenarios,
        );
        assert_eq!(duplicate_plain.len(), 1, "{duplicate_plain:?}");
        assert!(
            duplicate_plain[0]
                .message
                .contains("ran 2 time(s), expected 1"),
            "{}",
            duplicate_plain[0]
        );
    }

    #[test]
    fn staged_acceptance_copies_visible_roots_readonly_skips_symlinks_and_detects_visible_drift() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::create_dir_all(root.join("quality")).unwrap();
        std::fs::create_dir_all(root.join("specs/007-red")).unwrap();
        std::fs::create_dir_all(root.join("tests/acceptance/_harness")).unwrap();
        std::fs::create_dir_all(root.join("tests/acceptance/007-red")).unwrap();
        std::fs::create_dir_all(root.join("tests/acceptance/node_modules/@playwright/test"))
            .unwrap();
        std::fs::write(
            root.join("tests/acceptance/node_modules/@playwright/test/package.json"),
            r#"{"name":"@playwright/test","version":"1.65.2"}"#,
        )
        .unwrap();
        std::fs::write(root.join("AGENTS.md"), "# Agents\n").unwrap();
        std::fs::write(root.join("docs/glossary.md"), "# Glossary\n").unwrap();
        std::fs::write(root.join("docs/extra.md"), "v1\n").unwrap();
        std::fs::write(root.join("quality/review-rules.yaml"), "version: 1\n").unwrap();
        std::fs::write(root.join("specs/007-red/spec.md"), "# Spec\n").unwrap();

        #[cfg(unix)]
        let _outside = {
            let outside = tempfile::tempdir().unwrap();
            let secret = outside.path().join("secret.txt");
            std::fs::write(&secret, "do-not-copy\n").unwrap();
            std::os::unix::fs::symlink(&secret, root.join("docs/escape.txt")).unwrap();
            outside
        };

        let repo = Repo::new(root.to_path_buf(), None);
        let spec = SpecDir::parse("007-red").unwrap();
        let doc = SpecDoc {
            dir: spec.clone(),
            text: "# Spec\n".to_owned(),
            headings: vec![],
            tier: None,
            supersedes: vec![],
            scenarios: vec![],
            parse_errors: vec![],
            plan: None,
        };
        let staged = StagedAcceptance::create(&repo, &spec).unwrap();
        let exec_repo = staged.repo(&repo.tooling);

        for top in STAGED_VISIBLE_ROOTS {
            let meta = std::fs::symlink_metadata(staged.root.join(top)).unwrap();
            assert!(
                !meta.file_type().is_symlink(),
                "{top} must not be a symlink"
            );
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::symlink_metadata(staged.root.join("docs/escape.txt"))
                    .unwrap_err()
                    .kind(),
                std::io::ErrorKind::NotFound
            );
            let mode = std::fs::metadata(staged.root.join("AGENTS.md"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o444);
        }

        let before = InputSnapshot::capture_before(&exec_repo, &repo, &doc, None).unwrap();
        std::fs::write(root.join("docs/extra.md"), "v2\n").unwrap();
        std::fs::write(root.join("quality/added.yaml"), "new: true\n").unwrap();
        std::fs::remove_file(root.join("AGENTS.md")).unwrap();

        let after_source = InputSnapshot::capture_source(&repo, &doc).unwrap();
        let drift = before.drift(&after_source);
        assert!(
            drift.iter().any(|item| item.contains("docs/extra.md")),
            "{drift:?}"
        );
        assert!(
            drift.iter().any(|item| item.contains("quality/added.yaml")),
            "{drift:?}"
        );
        assert!(
            drift.iter().any(|item| item.contains("AGENTS.md")),
            "{drift:?}"
        );
    }

    #[test]
    fn snapshot_before_records_loaded_policy_and_detects_post_load_rule_or_glossary_edit() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::create_dir_all(root.join("quality")).unwrap();
        std::fs::create_dir_all(root.join("specs/007-red")).unwrap();
        std::fs::create_dir_all(root.join("tests/acceptance/harness")).unwrap();
        std::fs::create_dir_all(root.join("tests/acceptance/node_modules/@playwright/test"))
            .unwrap();
        std::fs::write(
            root.join("tests/acceptance/node_modules/@playwright/test/package.json"),
            r#"{"name":"@playwright/test","version":"1.65.2"}"#,
        )
        .unwrap();
        let initial_glossary =
            "# Glossary\n\n| Word | Meaning |\n| --- | --- |\n| Brand | A brand |\n";
        let initial_rules = "spec_layout:\n  spec_headings: []\n  plan_headings: []\nscenario_tags: []\nobservable: []\nbanned_phrases: []\nrisk_rules: []\nanti_cheat:\n  code_extensions: []\n  test_paths: []\n  rules: []\n";
        std::fs::write(root.join("docs/glossary.md"), initial_glossary).unwrap();
        std::fs::write(root.join("quality/review-rules.yaml"), initial_rules).unwrap();
        std::fs::write(root.join("specs/007-red/spec.md"), "# Spec 007\n").unwrap();

        let repo = Repo::new(root.to_path_buf(), None);
        let spec = SpecDir::parse("007-red").unwrap();
        let rules_text =
            crate::error::read(&repo.tooling.join(crate::rules::REVIEW_RULES)).unwrap();
        let glossary_text = crate::error::read(&repo.path("docs/glossary.md")).unwrap();
        let loaded_policy = LoadedPolicy::from_sources(&rules_text, &glossary_text);
        let checker = Checker::from_sources(&repo, &rules_text, &glossary_text).unwrap();
        assert!(checker.rules.scenario_tags.is_empty());
        let doc = SpecDoc {
            dir: spec,
            text: "# Spec 007\n".to_owned(),
            headings: vec![],
            tier: None,
            supersedes: vec![],
            scenarios: vec![],
            parse_errors: vec![],
            plan: None,
        };

        std::fs::write(
            root.join("quality/review-rules.yaml"),
            initial_rules.replace("scenario_tags: []", "scenario_tags: [\"@AC-1\"]"),
        )
        .unwrap();
        std::fs::write(
            root.join("docs/glossary.md"),
            format!("{initial_glossary}| Workspace | A workspace |\n"),
        )
        .unwrap();

        let before =
            InputSnapshot::capture_before(&repo, &repo, &doc, Some(&loaded_policy)).unwrap();
        assert_eq!(
            before
                .docs
                .get(crate::rules::REVIEW_RULES)
                .map(String::as_str),
            Some(lock::sha256_bytes(rules_text.as_bytes()).as_str())
        );
        assert_eq!(
            before.docs.get("docs/glossary.md").map(String::as_str),
            Some(lock::sha256_bytes(glossary_text.as_bytes()).as_str())
        );
        let after = InputSnapshot::capture_source(&repo, &doc).unwrap();
        let drift = before.drift(&after);
        assert!(
            drift.iter().any(|item| item.contains("review-rules.yaml")),
            "{drift:?}"
        );
        assert!(
            drift.iter().any(|item| item.contains("glossary.md")),
            "{drift:?}"
        );
    }

    #[test]
    fn spec_writer_lock_blocks_competing_writer_releases_on_drop_and_preserves_check() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let spec = SpecDir::parse("007-red").unwrap();
        std::fs::create_dir_all(root.join(spec.dir())).unwrap();
        std::fs::write(root.join(spec.spec()), "# Spec 007\n").unwrap();
        let repo = Repo::new(root.to_path_buf(), None);

        let held = SpecWriterLock::acquire(&repo, &spec).unwrap();
        let busy = SpecWriterLock::acquire(&repo, &spec)
            .err()
            .unwrap()
            .to_string();
        assert!(
            busy.contains("already running") && busy.contains("007-red"),
            "{busy}"
        );

        let lock_busy = lock(&repo, &spec, None, false).unwrap_err().to_string();
        assert!(
            lock_busy.contains("already running") && lock_busy.contains("007-red"),
            "{lock_busy}"
        );

        let check_err = lock(&repo, &spec, None, true).unwrap_err().to_string();
        assert!(!check_err.contains("already running"), "{check_err}");

        let entries: Vec<String> = std::fs::read_dir(root.join(spec.dir()))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries, ["spec.md"]);

        drop(held);
        let reacquired = SpecWriterLock::acquire(&repo, &spec);
        assert!(reacquired.is_ok());
    }

    #[test]
    fn red_reuse_paths_cover_staged_trees_exempt_own_pre_lock_and_avoid_false_matches() {
        let spec = SpecDir::parse("007-red").unwrap();
        let lock = locked();

        for path in [
            "AGENTS.md",
            "docs/adr/0001-tech-stack.md",
            "quality/roles.yaml",
            "specs/007-red/spec.md",
            "specs/008-other/acceptance.lock",
        ] {
            assert!(
                is_pre_lock_red_path(&spec, &lock, path),
                "pre-lock should include {path}"
            );
            assert!(
                is_post_lock_red_path(&spec, &lock, path),
                "post-lock should include {path}"
            );
        }

        assert!(!is_pre_lock_red_path(&spec, &lock, &spec.lock()));
        assert!(is_post_lock_red_path(&spec, &lock, &spec.lock()));

        for path in [
            "AGENTS.md.bak",
            "docs-extra/guide.md",
            "quality-extra/roles.yaml",
            "specs-archive/007-red/spec.md",
        ] {
            assert!(
                !is_pre_lock_red_path(&spec, &lock, path),
                "pre-lock should ignore {path}"
            );
            assert!(
                !is_post_lock_red_path(&spec, &lock, path),
                "post-lock should ignore {path}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn visible_walks_propagate_metadata_errors_on_enumerated_entries() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let locked_dir = root.join("docs/locked");
        std::fs::create_dir_all(&locked_dir).unwrap();
        let inner = locked_dir.join("secret.md");
        std::fs::write(&inner, "v1\n").unwrap();
        std::fs::set_permissions(&locked_dir, std::fs::Permissions::from_mode(0o400)).unwrap();

        let stat_denied = std::fs::symlink_metadata(&inner).is_err();
        let dst = dir.path().join("staged");
        let copy_res = copy_tree_readonly(&root.join("docs"), &dst);
        let mut hashes = BTreeMap::new();
        let hash_res = collect_visible_hashes(root, &mut hashes);

        std::fs::set_permissions(&locked_dir, std::fs::Permissions::from_mode(0o700)).unwrap();

        if stat_denied {
            assert!(
                copy_res.is_err(),
                "copy_tree_readonly must propagate stat error"
            );
            assert!(
                hash_res.is_err(),
                "collect_visible_hashes must propagate stat error"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn visible_hashes_keep_slash_and_backslash_paths_distinct() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("docs/a")).unwrap();
        let nested = root.join("docs/a/b.md");
        let backslash = root.join(r"docs/a\b.md");
        std::fs::write(&nested, "nested-v1\n").unwrap();
        std::fs::write(&backslash, "backslash-v1\n").unwrap();

        let mut before_visible = BTreeMap::new();
        collect_visible_hashes(root, &mut before_visible).unwrap();
        assert_eq!(before_visible.len(), 2, "{before_visible:?}");
        assert!(before_visible.contains_key(Path::new("docs/a/b.md")));
        assert!(before_visible.contains_key(Path::new(r"docs/a\b.md")));

        std::fs::write(&backslash, "backslash-v2\n").unwrap();
        let mut after_visible = BTreeMap::new();
        collect_visible_hashes(root, &mut after_visible).unwrap();

        let before = InputSnapshot {
            runner: "@playwright/test 1.65.2".into(),
            harness: BTreeMap::new(),
            support: BTreeMap::new(),
            tests: BTreeMap::new(),
            retires: BTreeMap::new(),
            config: BTreeMap::new(),
            visible: before_visible,
            docs: BTreeMap::new(),
        };
        let after = InputSnapshot {
            visible: after_visible,
            ..before.clone()
        };
        let drift = before.drift(&after);
        assert_eq!(drift.len(), 1, "{drift:?}");
        assert!(drift[0].contains(r"a\b.md"), "{drift:?}");
    }

    #[test]
    fn snapshot_keeps_separate_tooling_policy_distinct_from_staged_checkout_inputs() {
        let checkout_dir = tempfile::tempdir().unwrap();
        let tooling_dir = tempfile::tempdir().unwrap();
        let checkout = checkout_dir.path();
        let tooling = tooling_dir.path();

        std::fs::create_dir_all(checkout.join("docs")).unwrap();
        std::fs::create_dir_all(checkout.join("quality")).unwrap();
        std::fs::create_dir_all(checkout.join("specs/007-red")).unwrap();
        std::fs::create_dir_all(checkout.join("tests/acceptance/_harness")).unwrap();
        std::fs::create_dir_all(checkout.join("tests/acceptance/007-red")).unwrap();
        std::fs::create_dir_all(checkout.join("tests/acceptance/node_modules/@playwright/test"))
            .unwrap();
        std::fs::write(
            checkout.join("tests/acceptance/node_modules/@playwright/test/package.json"),
            r#"{"name":"@playwright/test","version":"1.65.2"}"#,
        )
        .unwrap();
        std::fs::write(checkout.join("docs/glossary.md"), "# Glossary\n").unwrap();
        std::fs::write(
            checkout.join("quality/review-rules.yaml"),
            "checkout_rules: v1\n",
        )
        .unwrap();
        std::fs::write(checkout.join("specs/007-red/spec.md"), "# Spec 007\n").unwrap();

        std::fs::create_dir_all(tooling.join("quality")).unwrap();
        std::fs::write(
            tooling.join("quality/review-rules.yaml"),
            "tooling_rules: v1\n",
        )
        .unwrap();

        let repo = Repo::new(checkout.to_path_buf(), Some(tooling.to_path_buf()));
        let spec = SpecDir::parse("007-red").unwrap();
        let rules_text =
            crate::error::read(&repo.tooling.join(crate::rules::REVIEW_RULES)).unwrap();
        let glossary_text = crate::error::read(&repo.path("docs/glossary.md")).unwrap();
        let loaded_policy = LoadedPolicy::from_sources(&rules_text, &glossary_text);
        let doc = SpecDoc {
            dir: spec.clone(),
            text: "# Spec 007\n".to_owned(),
            headings: vec![],
            tier: None,
            supersedes: vec![],
            scenarios: vec![],
            parse_errors: vec![],
            plan: None,
        };
        let staged = StagedAcceptance::create(&repo, &spec).unwrap();
        let exec_repo = staged.repo(&repo.tooling);
        let before =
            InputSnapshot::capture_before(&exec_repo, &repo, &doc, Some(&loaded_policy)).unwrap();

        assert_eq!(
            before
                .visible
                .get(Path::new(crate::rules::REVIEW_RULES))
                .map(String::as_str),
            Some(lock::sha256_bytes(b"checkout_rules: v1\n").as_str())
        );
        assert_eq!(
            before
                .docs
                .get(crate::rules::REVIEW_RULES)
                .map(String::as_str),
            Some(lock::sha256_bytes(b"tooling_rules: v1\n").as_str())
        );

        std::fs::write(
            checkout.join("quality/review-rules.yaml"),
            "checkout_rules: v2\n",
        )
        .unwrap();
        let after_checkout_edit = InputSnapshot::capture_source(&repo, &doc).unwrap();
        let checkout_drift = before.drift(&after_checkout_edit);
        assert!(
            checkout_drift
                .iter()
                .any(|item| item.contains("visible input") && item.contains("review-rules.yaml")),
            "{checkout_drift:?}"
        );

        std::fs::write(
            checkout.join("quality/review-rules.yaml"),
            "checkout_rules: v1\n",
        )
        .unwrap();
        std::fs::write(
            tooling.join("quality/review-rules.yaml"),
            "tooling_rules: v2\n",
        )
        .unwrap();
        let after_tooling_edit = InputSnapshot::capture_source(&repo, &doc).unwrap();
        let tooling_drift = before.drift(&after_tooling_edit);
        assert!(
            tooling_drift
                .iter()
                .any(|item| item.contains("spec input") && item.contains("review-rules.yaml")),
            "{tooling_drift:?}"
        );
    }

    #[test]
    fn cross_check_outcomes_rejects_outline_with_zero_example_rows() {
        let scenarios = vec![crate::scenarios::Scenario {
            title: "empty outline".into(),
            line: 1,
            tags: vec!["@AC-1".into()],
            outline: true,
            examples: 0,
            steps: vec![],
        }];
        let cases = vec![acceptance::TestCase {
            file: "tests/acceptance/001-good/ac-1.spec.ts".into(),
            title: "@AC-1 row ${row}".into(),
            line: 2,
            tags: vec!["@AC-1".into()],
        }];
        let row1 = Outcome {
            file: "tests/acceptance/001-good/ac-1.spec.ts".into(),
            title: "@AC-1 row 1".into(),
            line: Some(2),
            file_sha256_begin: None,
            file_sha256_end: None,
            verdict: Verdict::Red,
        };

        let findings = cross_check_outcomes_with_scenarios(&cases, &[row1], &scenarios);
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(
            findings[0].message.contains("no Examples rows"),
            "{}",
            findings[0]
        );
    }
}
