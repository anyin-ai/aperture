use std::path::{Path, PathBuf};

use quick_xml::events::Event;
use quick_xml::{Reader, XmlVersion};
use serde::Deserialize;
use serde_json::Value;

use crate::error::{Error, Result};

pub fn find(dir: &Path, extensions: &[&str]) -> Result<Vec<PathBuf>> {
    match std::fs::metadata(dir) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(Error::io(dir, &error)),
        Ok(meta) if !meta.is_dir() => {
            return Err(Error::new(format!(
                "{}: expected a directory of reports",
                dir.display()
            )));
        }
        Ok(_) => {}
    }
    let mut found = Vec::new();
    walk(dir, extensions, &mut found)?;
    found.sort();
    Ok(found)
}

fn walk(dir: &Path, extensions: &[&str], found: &mut Vec<PathBuf>) -> Result<()> {
    let entries = std::fs::read_dir(dir).map_err(|error| Error::io(dir, &error))?;
    for entry in entries {
        let entry = entry.map_err(|error| Error::io(dir, &error))?;
        let path = entry.path();
        let meta = std::fs::metadata(&path).map_err(|error| Error::io(&path, &error))?;
        if meta.is_dir() {
            walk(&path, extensions, found)?;
        } else if path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| extensions.contains(&ext))
        {
            found.push(path);
        }
    }
    Ok(())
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
    parse_sarif(&value).map_err(|error| Error::new(format!("{}: {error}", path.display())))
}

pub fn parse_sarif(value: &Value) -> std::result::Result<Vec<SarifResult>, String> {
    let root = value
        .as_object()
        .ok_or_else(|| "SARIF document must be a JSON object".to_owned())?;
    let version = root
        .get("version")
        .and_then(Value::as_str)
        .ok_or_else(|| "missing string field `version`".to_owned())?;
    if version != "2.1.0" {
        return Err(format!(
            "unsupported SARIF version {version:?}; expected \"2.1.0\""
        ));
    }
    let runs = root
        .get("runs")
        .and_then(Value::as_array)
        .ok_or_else(|| "missing array field `runs`".to_owned())?;
    if runs.is_empty() {
        return Err("`runs` must contain at least one tool run".to_owned());
    }
    let mut results = Vec::new();
    for (run_index, run_val) in runs.iter().enumerate() {
        let run = run_val
            .as_object()
            .ok_or_else(|| format!("`runs[{run_index}]` must be an object"))?;
        let driver = run
            .get("tool")
            .and_then(Value::as_object)
            .and_then(|tool| tool.get("driver"))
            .and_then(Value::as_object)
            .ok_or_else(|| format!("`runs[{run_index}].tool.driver` must be an object"))?;
        let name = driver
            .get("name")
            .and_then(Value::as_str)
            .filter(|name| !name.trim().is_empty())
            .ok_or_else(|| {
                format!("`runs[{run_index}].tool.driver.name` must be a non-empty string")
            })?;
        let _ = name;
        let run_results = run
            .get("results")
            .and_then(Value::as_array)
            .ok_or_else(|| format!("`runs[{run_index}].results` must be an array"))?;
        for (res_index, result_val) in run_results.iter().enumerate() {
            let result = result_val.as_object().ok_or_else(|| {
                format!("`runs[{run_index}].results[{res_index}]` must be an object")
            })?;
            let level = match result.get("level") {
                None => "warning",
                Some(val) => {
                    let level = val.as_str().ok_or_else(|| {
                        format!("`runs[{run_index}].results[{res_index}].level` must be a string")
                    })?;
                    if !matches!(level, "error" | "warning" | "note" | "none") {
                        return Err(format!(
                            "`runs[{run_index}].results[{res_index}].level` has unsupported SARIF level {level:?}; expected one of \"error\", \"warning\", \"note\", \"none\""
                        ));
                    }
                    level
                }
            };
            let rule = match result.get("ruleId") {
                None => "",
                Some(val) => val.as_str().ok_or_else(|| {
                    format!("`runs[{run_index}].results[{res_index}].ruleId` must be a string")
                })?,
            };
            let msg = result
                .get("message")
                .and_then(Value::as_object)
                .ok_or_else(|| {
                    format!("`runs[{run_index}].results[{res_index}].message` must be an object")
                })?;
            let text = match msg.get("text") {
                None => None,
                Some(val) => Some(val.as_str().ok_or_else(|| {
                    format!(
                        "`runs[{run_index}].results[{res_index}].message.text` must be a string"
                    )
                })?),
            };
            let id = match msg.get("id") {
                None => None,
                Some(val) => Some(val.as_str().ok_or_else(|| {
                    format!("`runs[{run_index}].results[{res_index}].message.id` must be a string")
                })?),
            };
            let message = text
                .filter(|value| !value.trim().is_empty())
                .or_else(|| id.filter(|value| !value.trim().is_empty()))
                .ok_or_else(|| {
                    format!(
                        "`runs[{run_index}].results[{res_index}].message` must include a non-empty `text` or `id`"
                    )
                })?;
            let physical = &result_val["locations"][0]["physicalLocation"];
            let uri = physical["artifactLocation"]["uri"]
                .as_str()
                .unwrap_or_default();
            let line = physical["region"]["startLine"].as_u64().unwrap_or(0);
            results.push(SarifResult {
                level: level.to_owned(),
                rule: rule.to_owned(),
                message: message.to_owned(),
                location: format!("{uri}:{line}"),
            });
        }
    }
    Ok(results)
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
    fn sarif_results_default_to_warnings_and_validate_structure() {
        let value: Value = serde_json::from_str(
            r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"eslint"}},"results":[
              {"level":"error","ruleId":"no-eval","message":{"text":"eval"},"locations":[{"physicalLocation":{"artifactLocation":{"uri":"a.ts"},"region":{"startLine":3}}}]},
              {"ruleId":"style","message":{"text":"s"}}]}]}"#,
        )
        .unwrap();
        let results = parse_sarif(&value).unwrap();
        assert_eq!(results[0].level, "error");
        assert_eq!(results[0].location, "a.ts:3");
        assert_eq!(results[1].level, "warning");

        let zero_finding: Value = serde_json::from_str(
            r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"clippy"}},"results":[]}]}"#,
        )
        .unwrap();
        assert!(parse_sarif(&zero_finding).unwrap().is_empty());

        for bad in [
            r#"{}"#,
            r#"{"version":"1.0.0","runs":[{"tool":{"driver":{"name":"x"}},"results":[]}]}"#,
            r#"{"version":"2.1.0","runs":[]}"#,
            r#"{"version":"2.1.0","runs":[{"results":[]}]}"#,
            r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":""}},"results":[]}]}"#,
            r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"x"}}}]}"#,
            r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"x"}},"results":"bad"}]}"#,
            r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"x"}},"results":[{"level":"ERROR","message":{"text":"lost"}}]}]}"#,
            r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"x"}},"results":[{}]}]}"#,
            r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"x"}},"results":[{"message":{}}]}]}"#,
        ] {
            let v: Value = serde_json::from_str(bad).unwrap();
            assert!(parse_sarif(&v).is_err(), "expected error for {bad}");
        }
    }

    #[test]
    fn find_distinguishes_absent_root_from_unreadable_subtree() {
        let dir = tempfile::tempdir().unwrap();
        assert!(
            find(&dir.path().join("missing"), &["sarif"])
                .unwrap()
                .is_empty()
        );

        let root = dir.path().join("sarif");
        let blocked = root.join("blocked");
        std::fs::create_dir_all(&blocked).unwrap();
        std::fs::write(root.join("ok.sarif"), "{}").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&blocked, std::fs::Permissions::from_mode(0o000)).unwrap();
            let err = find(&root, &["sarif"]).unwrap_err().to_string();
            std::fs::set_permissions(&blocked, std::fs::Permissions::from_mode(0o755)).unwrap();
            assert!(err.contains("blocked"), "{err}");
        }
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
