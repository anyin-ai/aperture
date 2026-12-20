use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::LazyLock;

use regex::Regex;
use serde::Deserialize;

use crate::error::{Error, Result};
use crate::markdown;

const BRIDGE: &str = include_str!("scenarios.mjs");

static OUTLINE_ROW_AFTER_TAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(?:\s*[:\-]\s*|\s+)row\s+(\d+)(?:$|\s|:(?:$|\D))").unwrap());
static OUTLINE_ROW_IN_PARENS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:^|\s)\(\s*row\s+(\d+)(?:\s*|\s+[^()]*|:(?:[^\d()][^()]*)?)\)\s*$").unwrap()
});
static OUTLINE_ROW_PAREN_MARKER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\(\s*row\b").unwrap());

fn is_tag_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'@')
}

pub(crate) fn outline_row_id(name: &str, tag: &str) -> Option<usize> {
    if tag.is_empty() {
        return None;
    }
    let bytes = name.as_bytes();
    let step = tag.chars().next().map_or(1, char::len_utf8);
    let mut start = 0;
    while let Some(offset) = name[start..].find(tag) {
        let pos = start + offset;
        let end = pos + tag.len();
        let before_ok = pos == 0 || !is_tag_char(bytes[pos - 1]);
        let after_ok = end == bytes.len() || !is_tag_char(bytes[end]);
        if before_ok && after_ok {
            let rest = &name[end..];
            if let Some(captures) = OUTLINE_ROW_AFTER_TAG.captures(rest)
                && let Some(row) = captures[1].parse::<usize>().ok().filter(|&row| row > 0)
            {
                return Some(row);
            }
            if OUTLINE_ROW_PAREN_MARKER.find_iter(rest).count() == 1
                && let Some(captures) = OUTLINE_ROW_IN_PARENS.captures(rest)
                && let Some(row) = captures[1].parse::<usize>().ok().filter(|&row| row > 0)
            {
                return Some(row);
            }
        }
        start = pos + step;
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepKind {
    Given,
    When,
    Then,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub keyword: String,
    pub kind: StepKind,
    pub text: String,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scenario {
    pub title: String,
    pub line: usize,
    pub tags: Vec<String>,
    pub outline: bool,
    pub examples: usize,
    pub steps: Vec<Step>,
}

impl Scenario {
    pub fn ac_tag(&self) -> Option<&str> {
        self.tags
            .iter()
            .map(String::as_str)
            .find(|tag| is_ac_tag(tag))
    }

    pub fn ac_tags(&self) -> Vec<&str> {
        self.tags
            .iter()
            .map(String::as_str)
            .filter(|tag| is_ac_tag(tag))
            .collect()
    }

    pub fn label(&self) -> String {
        match self.ac_tag() {
            Some(tag) => format!("{tag} {:?}", self.title),
            None => format!("scenario {:?}", self.title),
        }
    }

    pub fn count(&self, kind: StepKind) -> usize {
        self.steps.iter().filter(|step| step.kind == kind).count()
    }
}

pub fn is_ac_tag(tag: &str) -> bool {
    tag.strip_prefix("@AC-")
        .is_some_and(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Parsed {
    pub scenarios: Vec<Scenario>,
    pub errors: Vec<(usize, String)>,
}

#[derive(Deserialize)]
struct Output {
    errors: Vec<OutputError>,
    scenarios: Vec<OutputScenario>,
    other: Vec<OutputOther>,
}

#[derive(Deserialize)]
struct OutputError {
    line: usize,
    message: String,
}

#[derive(Deserialize)]
struct OutputOther {
    kind: String,
    line: usize,
}

#[derive(Deserialize)]
struct OutputScenario {
    keyword: String,
    name: String,
    line: usize,
    tags: Vec<OutputTag>,
    steps: Vec<OutputStep>,
    examples: usize,
}

#[derive(Deserialize)]
struct OutputTag {
    name: String,
}

#[derive(Deserialize)]
struct OutputStep {
    keyword: String,
    #[serde(rename = "type")]
    kind: String,
    text: String,
    line: usize,
}

pub fn feature_text(title: &str, spec: &str) -> String {
    let total = spec.lines().count();
    let mut keep: Vec<Option<String>> = vec![None; total];
    for block in markdown::fenced_blocks(spec, "gherkin") {
        for (offset, content) in block.lines.into_iter().enumerate() {
            let index = block.first_line - 1 + offset;
            if index >= keep.len() {
                keep.resize(index + 1, None);
            }
            keep[index] = Some(content);
        }
    }
    let mut out = format!("Feature: {title}\n");
    for line in keep.into_iter().skip(1) {
        if let Some(content) = line {
            out.push_str(&content);
        }
        out.push('\n');
    }
    out
}

pub fn parse(tooling: &Path, title: &str, spec: &str) -> Result<Parsed> {
    let acceptance = tooling.join(crate::repo::ACCEPTANCE);
    let mut child = Command::new("node")
        .arg("--input-type=module")
        .arg("-e")
        .arg(BRIDGE)
        .arg(&acceptance)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| Error::new(format!("cannot run node to parse scenarios: {error}")))?;
    child
        .stdin
        .take()
        .ok_or_else(|| Error::new("cannot write to node"))?
        .write_all(feature_text(title, spec).as_bytes())
        .map_err(|error| Error::new(format!("cannot write to node: {error}")))?;
    let output = child
        .wait_with_output()
        .map_err(|error| Error::new(format!("node failed: {error}")))?;
    if !output.status.success() {
        return Err(Error::new(format!(
            "the scenario parser failed; run `pnpm install --dir {}`: {}",
            acceptance.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    let parsed: Output = serde_json::from_slice(&output.stdout)
        .map_err(|error| Error::new(format!("the scenario parser wrote bad output: {error}")))?;
    Ok(convert(parsed))
}

fn convert(output: Output) -> Parsed {
    let mut errors: Vec<(usize, String)> = output
        .errors
        .into_iter()
        .map(|error| (error.line, error.message))
        .collect();
    errors.extend(output.other.into_iter().map(|other| {
        (
            other.line,
            format!(
                "a {} is not allowed; write each scenario on its own",
                other.kind
            ),
        )
    }));
    let scenarios = output
        .scenarios
        .into_iter()
        .map(|scenario| {
            let mut previous = StepKind::Unknown;
            let steps = scenario
                .steps
                .into_iter()
                .map(|step| {
                    let kind = match step.kind.as_str() {
                        "Context" => StepKind::Given,
                        "Action" => StepKind::When,
                        "Outcome" => StepKind::Then,
                        _ => previous,
                    };
                    previous = kind;
                    Step {
                        keyword: step.keyword,
                        kind,
                        text: step.text,
                        line: step.line,
                    }
                })
                .collect();
            Scenario {
                title: scenario.name,
                line: scenario.line,
                tags: scenario.tags.into_iter().map(|tag| tag.name).collect(),
                outline: scenario.keyword.contains("Outline")
                    || scenario.keyword.contains("Template"),
                examples: scenario.examples,
                steps,
            }
        })
        .collect();
    Parsed { scenarios, errors }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_feature_keeps_spec_line_numbers() {
        let spec =
            "# 001. Title\n\nProse.\n\n```gherkin\n@AC-1 @persona-developer\nScenario: x\n```\n";
        let feature = feature_text("001", spec);
        let lines: Vec<&str> = feature.lines().collect();
        assert_eq!(lines[0], "Feature: 001");
        assert_eq!(lines[5], "@AC-1 @persona-developer");
        assert_eq!(lines[6], "Scenario: x");
        assert_eq!(lines[2], "");
    }

    #[test]
    fn the_feature_uses_parsed_fence_contents_inside_blockquotes() {
        let spec =
            "# 001. Title\n\n> ```gherkin\n> @AC-1 @persona-developer\n> Scenario: quoted\n> ```\n";
        let feature = feature_text("001", spec);
        let lines: Vec<&str> = feature.lines().collect();
        assert_eq!(lines[0], "Feature: 001");
        assert_eq!(lines[3], "@AC-1 @persona-developer");
        assert_eq!(lines[4], "Scenario: quoted");
    }

    #[test]
    fn and_takes_the_kind_of_the_step_before_it() {
        let output: Output = serde_json::from_str(
            r#"{"errors":[],"other":[],"scenarios":[{"keyword":"Scenario","name":"x","line":2,
            "tags":[{"name":"@AC-1"}],"examples":0,"steps":[
              {"keyword":"Given","type":"Context","text":"a","line":3},
              {"keyword":"When","type":"Action","text":"b","line":4},
              {"keyword":"And","type":"Conjunction","text":"c","line":5},
              {"keyword":"Then","type":"Outcome","text":"d","line":6}]}]}"#,
        )
        .unwrap();
        let parsed = convert(output);
        let scenario = &parsed.scenarios[0];
        assert_eq!(scenario.count(StepKind::When), 2);
        assert_eq!(scenario.count(StepKind::Then), 1);
        assert_eq!(scenario.ac_tag(), Some("@AC-1"));
    }

    #[test]
    fn a_background_is_reported() {
        let output: Output = serde_json::from_str(
            r#"{"errors":[],"scenarios":[],"other":[{"kind":"Background","line":4}]}"#,
        )
        .unwrap();
        let parsed = convert(output);
        assert_eq!(parsed.errors[0].0, 4);
        assert!(parsed.errors[0].1.contains("Background"));
    }

    #[test]
    fn ac_tags_need_a_number() {
        assert!(is_ac_tag("@AC-12"));
        assert!(!is_ac_tag("@AC-"));
        assert!(!is_ac_tag("@AC-x"));
        assert!(!is_ac_tag("@persona-developer"));
    }

    #[test]
    fn outline_row_id_accepts_valid_integer_markers() {
        assert_eq!(outline_row_id("@AC-1 row 1", "@AC-1"), Some(1));
        assert_eq!(outline_row_id("@AC-1 row 1: Ada", "@AC-1"), Some(1));
        assert_eq!(outline_row_id("@AC-1 row 1:Alice", "@AC-1"), Some(1));
        assert_eq!(outline_row_id("@AC-1 row 2 - Ada", "@AC-1"), Some(2));
        assert_eq!(
            outline_row_id("@AC-1: row 3 shows greeting", "@AC-1"),
            Some(3)
        );
        assert_eq!(outline_row_id("@AC-1 - ROW 4:", "@AC-1"), Some(4));
        assert_eq!(outline_row_id("@AC-1 greets Ada (row 1)", "@AC-1"), Some(1));
        assert_eq!(outline_row_id("@AC-1 greets Ada (ROW 2)", "@AC-1"), Some(2));
        assert_eq!(
            outline_row_id("@AC-1 greets Ada (row 3: Ada)", "@AC-1"),
            Some(3)
        );
        assert_eq!(
            outline_row_id("@AC-1 greets Ada (row 4:Ada)", "@AC-1"),
            Some(4)
        );
        assert_eq!(
            outline_row_id("@AC-1 greets Ada (admin) (row 5)", "@AC-1"),
            Some(5)
        );
    }

    #[test]
    fn outline_row_id_rejects_decimal_and_punctuation_continuations() {
        assert_eq!(outline_row_id("@AC-1 row 1.5", "@AC-1"), None);
        assert_eq!(outline_row_id("@AC-1 row 1.0", "@AC-1"), None);
        assert_eq!(outline_row_id("@AC-1 row 1.", "@AC-1"), None);
        assert_eq!(outline_row_id("@AC-1 row 1,5", "@AC-1"), None);
        assert_eq!(outline_row_id("@AC-1 row 1-2", "@AC-1"), None);
        assert_eq!(outline_row_id("@AC-1 row 1/2", "@AC-1"), None);
        assert_eq!(outline_row_id("@AC-1 row 1:2", "@AC-1"), None);
        assert_eq!(outline_row_id("@AC-1 row 1a", "@AC-1"), None);
        assert_eq!(outline_row_id("@AC-1 row 0", "@AC-1"), None);
        assert_eq!(outline_row_id("@AC-1 greets Ada (row 1.5)", "@AC-1"), None);
        assert_eq!(outline_row_id("@AC-1 greets Ada (row 1.0)", "@AC-1"), None);
        assert_eq!(outline_row_id("@AC-1 greets Ada (row 1.)", "@AC-1"), None);
        assert_eq!(outline_row_id("@AC-1 greets Ada (row 1,5)", "@AC-1"), None);
        assert_eq!(outline_row_id("@AC-1 greets Ada (row 1-2)", "@AC-1"), None);
        assert_eq!(outline_row_id("@AC-1 greets Ada (row 1/2)", "@AC-1"), None);
        assert_eq!(outline_row_id("@AC-1 greets Ada (row 1:2)", "@AC-1"), None);
        assert_eq!(outline_row_id("@AC-1 greets Ada (row 1a)", "@AC-1"), None);
        assert_eq!(outline_row_id("@AC-1 greets Ada (row 0)", "@AC-1"), None);
        assert_eq!(
            outline_row_id("@AC-1 greets Ada (row 1) (row 2)", "@AC-1"),
            None
        );
        assert_eq!(outline_row_id("@AC-1 greets (row 1) Ada", "@AC-1"), None);
    }
}
