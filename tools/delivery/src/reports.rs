use std::path::{Path, PathBuf};

use quick_xml::events::Event;
use quick_xml::{Reader, XmlVersion};
use serde::Deserialize;
use serde_json::Value;

use crate::error::{Error, Result};

pub fn find(dir: &Path, extensions: &[&str]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    walk(dir, extensions, &mut found);
    found.sort();
    found
}

fn walk(dir: &Path, extensions: &[&str], found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, extensions, found);
        } else if path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| extensions.contains(&ext))
        {
            found.push(path);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaseResult {
    Passed,
    Failed(String),
    Skipped,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JunitCase {
    pub classname: String,
    pub name: String,
    pub result: CaseResult,
}

pub fn junit(path: &Path) -> Result<Vec<JunitCase>> {
    parse_junit(&crate::error::read(path)?)
        .map_err(|error| Error::new(format!("{}: {error}", path.display())))
}

pub fn parse_junit(xml: &str) -> std::result::Result<Vec<JunitCase>, String> {
    let mut reader = Reader::from_str(xml);
    let mut cases = Vec::new();
    let mut current: Option<JunitCase> = None;
    loop {
        let event = reader.read_event().map_err(|error| error.to_string())?;
        let (start, empty) = match &event {
            Event::Start(element) => (Some(element.clone()), false),
            Event::Empty(element) => (Some(element.clone()), true),
            Event::End(element) => {
                if element.name().as_ref() == "testcase"
                    && let Some(case) = current.take()
                {
                    cases.push(case);
                }
                (None, false)
            }
            Event::Eof => break,
            _ => (None, false),
        };
        let Some(element) = start else { continue };
        let attribute = |key: &str| -> String {
            element
                .attributes()
                .flatten()
                .find(|attribute| attribute.key.as_ref() == key)
                .and_then(|attribute| {
                    attribute
                        .normalized_value(XmlVersion::Implicit1_0)
                        .ok()
                        .map(|value| value.into_owned())
                })
                .unwrap_or_default()
        };
        match element.name().as_ref() {
            "testcase" => {
                let case = JunitCase {
                    classname: attribute("classname"),
                    name: attribute("name"),
                    result: CaseResult::Passed,
                };
                if empty {
                    cases.push(case);
                } else {
                    current = Some(case);
                }
            }
            "failure" | "error" => {
                if let Some(case) = current.as_mut() {
                    case.result = CaseResult::Failed(attribute("message"));
                }
            }
            "skipped" => {
                if let Some(case) = current.as_mut() {
                    case.result = CaseResult::Skipped;
                }
            }
            _ => {}
        }
    }
    Ok(cases)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SarifResult {
    pub level: String,
    pub rule: String,
    pub message: String,
    pub location: String,
}

pub fn sarif(path: &Path) -> Result<Vec<SarifResult>> {
    let text = crate::error::read(path)?;
    let value: Value = serde_json::from_str(&text)
        .map_err(|error| Error::new(format!("{}: {error}", path.display())))?;
    Ok(parse_sarif(&value))
}

pub fn parse_sarif(value: &Value) -> Vec<SarifResult> {
    let mut results = Vec::new();
    for run in value["runs"].as_array().into_iter().flatten() {
        for result in run["results"].as_array().into_iter().flatten() {
            let physical = &result["locations"][0]["physicalLocation"];
            let uri = physical["artifactLocation"]["uri"]
                .as_str()
                .unwrap_or_default();
            let line = physical["region"]["startLine"].as_u64().unwrap_or(0);
            results.push(SarifResult {
                level: result["level"].as_str().unwrap_or("warning").to_owned(),
                rule: result["ruleId"].as_str().unwrap_or_default().to_owned(),
                message: result["message"]["text"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
                location: format!("{uri}:{line}"),
            });
        }
    }
    results
}

#[derive(Debug, Clone, Deserialize)]
pub struct MutationReport {
    pub files: std::collections::BTreeMap<String, MutationFile>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MutationFile {
    pub mutants: Vec<Mutant>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Mutant {
    #[serde(default)]
    pub id: String,
    #[serde(rename = "mutatorName")]
    pub mutator: String,
    pub status: String,
    pub location: MutantLocation,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MutantLocation {
    pub start: Position,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Position {
    pub line: usize,
}

impl Mutant {
    pub fn detected(&self) -> Option<bool> {
        match self.status.as_str() {
            "Killed" | "Timeout" => Some(true),
            "Survived" | "NoCoverage" => Some(false),
            _ => None,
        }
    }
}

pub fn mutation(path: &Path) -> Result<MutationReport> {
    let text = crate::error::read(path)?;
    serde_json::from_str(&text).map_err(|error| Error::new(format!("{}: {error}", path.display())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn junit_cases_carry_their_result() {
        let xml = r#"<testsuites><testsuite name="s">
            <testcase name="@AC-1 one" classname="001-good/ac-1.spec.ts" time="1"/>
            <testcase name="@AC-2 two" classname="001-good/ac-2.spec.ts"><failure message="expect failed" type="expect.toBe">x</failure></testcase>
            <testcase name="@AC-3 three" classname="001-good/ac-3.spec.ts"><skipped/></testcase>
            <testcase name="@AC-4 four" classname="001-good/ac-4.spec.ts"><error message="boom" type="TypeError"/></testcase>
        </testsuite></testsuites>"#;
        let cases = parse_junit(xml).unwrap();
        assert_eq!(cases.len(), 4);
        assert_eq!(cases[0].result, CaseResult::Passed);
        assert_eq!(cases[1].result, CaseResult::Failed("expect failed".into()));
        assert_eq!(cases[2].result, CaseResult::Skipped);
        assert_eq!(cases[3].result, CaseResult::Failed("boom".into()));
        assert_eq!(cases[1].classname, "001-good/ac-2.spec.ts");
    }

    #[test]
    fn sarif_results_default_to_warnings() {
        let value: Value = serde_json::from_str(
            r#"{"runs":[{"results":[
              {"level":"error","ruleId":"no-eval","message":{"text":"eval"},"locations":[{"physicalLocation":{"artifactLocation":{"uri":"a.ts"},"region":{"startLine":3}}}]},
              {"ruleId":"style","message":{"text":"s"}}]}]}"#,
        )
        .unwrap();
        let results = parse_sarif(&value);
        assert_eq!(results[0].level, "error");
        assert_eq!(results[0].location, "a.ts:3");
        assert_eq!(results[1].level, "warning");
    }

    #[test]
    fn mutants_count_as_detected_or_not() {
        let report: MutationReport = serde_json::from_str(
            r#"{"schemaVersion":"1","files":{"a.rs":{"language":"rust","source":"","mutants":[
              {"id":"1","mutatorName":"x","status":"Killed","location":{"start":{"line":1,"column":1},"end":{"line":1,"column":2}}},
              {"id":"2","mutatorName":"y","status":"NoCoverage","location":{"start":{"line":2,"column":1},"end":{"line":2,"column":2}}},
              {"id":"3","mutatorName":"z","status":"CompileError","location":{"start":{"line":3,"column":1},"end":{"line":3,"column":2}}}]}}}"#,
        )
        .unwrap();
        let detected: Vec<_> = report.files["a.rs"]
            .mutants
            .iter()
            .map(Mutant::detected)
            .collect();
        assert_eq!(detected, [Some(true), Some(false), None]);
    }
}
