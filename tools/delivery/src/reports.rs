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
    let trimmed = xml.trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() {
        return Err("empty JUnit XML".to_owned());
    }
    if !trimmed.starts_with('<') || !trimmed.ends_with('>') {
        return Err("malformed or truncated JUnit XML".to_owned());
    }
    let mut reader = Reader::from_str(trimmed);
    let mut cases = Vec::new();
    let mut current: Option<JunitCase> = None;
    let mut stack: Vec<String> = Vec::new();
    let mut saw_root = false;
    loop {
        let event = reader.read_event().map_err(|error| error.to_string())?;
        let (start, empty) = match &event {
            Event::Start(element) => (Some(element.clone()), false),
            Event::Empty(element) => (Some(element.clone()), true),
            Event::End(element) => {
                let name = element.name();
                let tag = name.as_ref();
                match stack.pop() {
                    Some(open) if open == tag => {}
                    Some(open) => {
                        return Err(format!("mismatched closing tag </{tag}> for <{open}>"));
                    }
                    None => return Err(format!("unexpected closing tag </{tag}>")),
                }
                if tag == "testcase"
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
        let name = element.name();
        let tag = name.as_ref();
        if stack.is_empty() {
            if saw_root {
                return Err("unexpected second root element in JUnit XML".to_owned());
            }
            if !matches!(tag, "testsuites" | "testsuite") {
                return Err(format!(
                    "unexpected JUnit root element <{tag}>; expected <testsuites> or <testsuite>"
                ));
            }
            saw_root = true;
        }
        let mut attrs = Vec::new();
        for attr in element.attributes() {
            let attr = attr.map_err(|error| format!("malformed XML attribute: {error}"))?;
            let value = attr
                .normalized_value(XmlVersion::Implicit1_0)
                .map_err(|error| format!("invalid XML attribute {:?}: {error}", attr.key.as_ref()))?
                .into_owned();
            attrs.push((attr.key.as_ref().to_owned(), value));
        }
        let attribute = |key: &str| -> String {
            attrs
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.clone())
                .unwrap_or_default()
        };
        if !empty {
            stack.push(tag.to_owned());
        }
        match tag {
            "testcase" => {
                if current.is_some() {
                    return Err("nested <testcase> element in JUnit XML".to_owned());
                }
                let name = attribute("name");
                if name.trim().is_empty() {
                    return Err(
                        "JUnit <testcase> is missing a non-empty `name` attribute".to_owned()
                    );
                }
                let case = JunitCase {
                    classname: attribute("classname"),
                    name,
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
                if let Some(case) = current.as_mut()
                    && !matches!(case.result, CaseResult::Failed(_))
                {
                    case.result = CaseResult::Skipped;
                }
            }
            _ => {}
        }
    }
    if !saw_root {
        return Err("JUnit XML has no <testsuites> or <testsuite> root element".to_owned());
    }
    if !stack.is_empty() || current.is_some() {
        return Err(format!(
            "truncated JUnit XML: unclosed element(s) {}",
            stack.join(", ")
        ));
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

fn validate_sarif_level(level: &str, context: &str) -> std::result::Result<(), String> {
    if !matches!(level, "error" | "warning" | "note" | "none") {
        return Err(format!(
            "{context} has unsupported SARIF level {level:?}; expected one of \"error\", \"warning\", \"note\", \"none\""
        ));
    }
    Ok(())
}

fn sarif_rules<'a>(
    component: &'a serde_json::Map<String, Value>,
    context: &str,
) -> std::result::Result<&'a [Value], String> {
    match component.get("rules") {
        None => Ok(&[]),
        Some(val) => {
            let rules = val
                .as_array()
                .ok_or_else(|| format!("{context}.rules must be an array"))?;
            for (index, rule) in rules.iter().enumerate() {
                if !rule.is_object() {
                    return Err(format!("{context}.rules[{index}] must be an object"));
                }
            }
            Ok(rules.as_slice())
        }
    }
}

fn sarif_rule_level<'a>(
    rule: &'a Value,
    context: &str,
) -> std::result::Result<Option<&'a str>, String> {
    let Some(default_config) = rule.get("defaultConfiguration") else {
        return Ok(None);
    };
    let config = default_config
        .as_object()
        .ok_or_else(|| format!("{context}.defaultConfiguration must be an object"))?;
    match config.get("level") {
        None => Ok(None),
        Some(val) => {
            let level = val
                .as_str()
                .ok_or_else(|| format!("{context}.defaultConfiguration.level must be a string"))?;
            validate_sarif_level(level, &format!("{context}.defaultConfiguration.level"))?;
            Ok(Some(level))
        }
    }
}

fn resolve_sarif_rule<'a>(
    result: &serde_json::Map<String, Value>,
    driver: &'a serde_json::Map<String, Value>,
    driver_rules: &'a [Value],
    extensions: &'a [(Option<&'a str>, &'a [Value])],
    rule_id: &str,
    context: &str,
) -> std::result::Result<Option<&'a Value>, String> {
    if let Some(rule_ref_val) = result.get("rule") {
        let rule_ref = rule_ref_val
            .as_object()
            .ok_or_else(|| format!("{context}.rule must be an object"))?;
        let rules = if let Some(tc_val) = rule_ref.get("toolComponent") {
            let tc = tc_val
                .as_object()
                .ok_or_else(|| format!("{context}.rule.toolComponent must be an object"))?;
            if let Some(idx_val) = tc.get("index") {
                let idx = idx_val.as_i64().ok_or_else(|| {
                    format!("{context}.rule.toolComponent.index must be an integer")
                })?;
                if idx < 0 {
                    driver_rules
                } else {
                    extensions
                        .get(idx as usize)
                        .map(|(_, rules)| *rules)
                        .unwrap_or(&[])
                }
            } else if let Some(guid_val) = tc.get("guid") {
                let guid = guid_val
                    .as_str()
                    .ok_or_else(|| format!("{context}.rule.toolComponent.guid must be a string"))?;
                if driver.get("guid").and_then(Value::as_str) == Some(guid) {
                    driver_rules
                } else {
                    extensions
                        .iter()
                        .find(|(ext_guid, _)| *ext_guid == Some(guid))
                        .map(|(_, rules)| *rules)
                        .unwrap_or(&[])
                }
            } else {
                driver_rules
            }
        } else {
            driver_rules
        };
        if let Some(idx_val) = rule_ref.get("index") {
            let idx = idx_val
                .as_i64()
                .ok_or_else(|| format!("{context}.rule.index must be an integer"))?;
            if idx >= 0 {
                return Ok(rules.get(idx as usize));
            }
        }
        if let Some(id_val) = rule_ref.get("id") {
            let id = id_val
                .as_str()
                .ok_or_else(|| format!("{context}.rule.id must be a string"))?;
            return Ok(rules
                .iter()
                .find(|r| r.get("id").and_then(Value::as_str) == Some(id)));
        }
    }
    if let Some(idx_val) = result.get("ruleIndex") {
        let idx = idx_val
            .as_i64()
            .ok_or_else(|| format!("{context}.ruleIndex must be an integer"))?;
        if idx >= 0 {
            return Ok(driver_rules.get(idx as usize));
        }
    }
    if !rule_id.is_empty() {
        return Ok(driver_rules
            .iter()
            .find(|r| r.get("id").and_then(Value::as_str) == Some(rule_id)));
    }
    Ok(None)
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
        let tool = run
            .get("tool")
            .and_then(Value::as_object)
            .ok_or_else(|| format!("`runs[{run_index}].tool` must be an object"))?;
        let driver = tool
            .get("driver")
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
        let driver_rules = sarif_rules(driver, &format!("`runs[{run_index}].tool.driver`"))?;
        let mut extensions: Vec<(Option<&str>, &[Value])> = Vec::new();
        if let Some(ext_val) = tool.get("extensions") {
            let ext_arr = ext_val
                .as_array()
                .ok_or_else(|| format!("`runs[{run_index}].tool.extensions` must be an array"))?;
            for (ext_index, ext_item) in ext_arr.iter().enumerate() {
                let ext = ext_item.as_object().ok_or_else(|| {
                    format!("`runs[{run_index}].tool.extensions[{ext_index}]` must be an object")
                })?;
                let ext_guid = ext.get("guid").and_then(Value::as_str);
                let ext_rules = sarif_rules(
                    ext,
                    &format!("`runs[{run_index}].tool.extensions[{ext_index}]`"),
                )?;
                extensions.push((ext_guid, ext_rules));
            }
        }
        if let Some(invocations_val) = run.get("invocations") {
            let invocations = invocations_val
                .as_array()
                .ok_or_else(|| format!("`runs[{run_index}].invocations` must be an array"))?;
            for (inv_index, inv_val) in invocations.iter().enumerate() {
                let inv = inv_val.as_object().ok_or_else(|| {
                    format!("`runs[{run_index}].invocations[{inv_index}]` must be an object")
                })?;
                let succeeded = inv
                    .get("executionSuccessful")
                    .and_then(Value::as_bool)
                    .ok_or_else(|| {
                        format!(
                            "`runs[{run_index}].invocations[{inv_index}].executionSuccessful` must be a boolean"
                        )
                    })?;
                if !succeeded {
                    return Err(format!(
                        "`runs[{run_index}].invocations[{inv_index}]` failed (executionSuccessful: false)"
                    ));
                }
            }
        }
        let run_results = run
            .get("results")
            .and_then(Value::as_array)
            .ok_or_else(|| format!("`runs[{run_index}].results` must be an array"))?;
        for (res_index, result_val) in run_results.iter().enumerate() {
            let context = format!("`runs[{run_index}].results[{res_index}]`");
            let result = result_val
                .as_object()
                .ok_or_else(|| format!("{context} must be an object"))?;
            let kind = match result.get("kind") {
                None => "fail",
                Some(val) => {
                    let kind = val
                        .as_str()
                        .ok_or_else(|| format!("{context}.kind must be a string"))?;
                    if !matches!(
                        kind,
                        "notApplicable" | "pass" | "fail" | "review" | "open" | "informational"
                    ) {
                        return Err(format!(
                            "{context}.kind has unsupported SARIF kind {kind:?}"
                        ));
                    }
                    kind
                }
            };
            let rule_id = match result.get("ruleId") {
                None => "",
                Some(val) => val
                    .as_str()
                    .ok_or_else(|| format!("{context}.ruleId must be a string"))?,
            };
            let resolved_rule =
                resolve_sarif_rule(result, driver, driver_rules, &extensions, rule_id, &context)?;
            let level = match result.get("level") {
                Some(val) => {
                    let level = val
                        .as_str()
                        .ok_or_else(|| format!("{context}.level must be a string"))?;
                    validate_sarif_level(level, &format!("{context}.level"))?;
                    level
                }
                None if kind != "fail" => "none",
                None => match resolved_rule {
                    Some(rule_obj) => sarif_rule_level(rule_obj, &context)?.unwrap_or("warning"),
                    None => "warning",
                },
            };
            let rule = if !rule_id.is_empty() {
                rule_id
            } else {
                resolved_rule
                    .and_then(|r| r.get("id"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
            };
            let msg = result
                .get("message")
                .and_then(Value::as_object)
                .ok_or_else(|| format!("{context}.message must be an object"))?;
            let text = match msg.get("text") {
                None => None,
                Some(val) => Some(
                    val.as_str()
                        .ok_or_else(|| format!("{context}.message.text must be a string"))?,
                ),
            };
            let id = match msg.get("id") {
                None => None,
                Some(val) => Some(
                    val.as_str()
                        .ok_or_else(|| format!("{context}.message.id must be a string"))?,
                ),
            };
            let message = text
                .filter(|value| !value.trim().is_empty())
                .or_else(|| id.filter(|value| !value.trim().is_empty()))
                .ok_or_else(|| {
                    format!("{context}.message must include a non-empty `text` or `id`")
                })?;
            if let Some(locs) = result.get("locations")
                && !locs.is_array()
            {
                return Err(format!("{context}.locations must be an array"));
            }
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
    #[serde(rename = "schemaVersion")]
    pub schema_version: String,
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

pub fn parse_mutation(text: &str) -> std::result::Result<MutationReport, String> {
    let report: MutationReport = serde_json::from_str(text).map_err(|error| error.to_string())?;
    if !matches!(report.schema_version.as_str(), "1" | "2") {
        return Err(format!(
            "unsupported mutation report schemaVersion {:?}; expected \"1\" or \"2\"",
            report.schema_version
        ));
    }
    for (file_path, file) in &report.files {
        if file_path.trim().is_empty() {
            return Err("mutation report contains an empty file path".to_owned());
        }
        for (index, mutant) in file.mutants.iter().enumerate() {
            if mutant.mutator.trim().is_empty() {
                return Err(format!(
                    "mutation report {file_path} mutant[{index}] has an empty mutatorName"
                ));
            }
            if mutant.location.start.line == 0 {
                return Err(format!(
                    "mutation report {file_path} mutant[{index}] has invalid line 0"
                ));
            }
            match mutant.status.as_str() {
                "Killed" | "Timeout" | "Survived" | "NoCoverage" | "CompileError"
                | "RuntimeError" | "Ignored" => {}
                "Pending" => {
                    return Err(format!(
                        "mutation report {file_path} mutant[{index}] is Pending; report is incomplete"
                    ));
                }
                other => {
                    return Err(format!(
                        "mutation report {file_path} mutant[{index}] has unsupported status {other:?}"
                    ));
                }
            }
        }
    }
    Ok(report)
}

pub fn mutation(path: &Path) -> Result<MutationReport> {
    let text = crate::error::read(path)?;
    parse_mutation(&text).map_err(|error| Error::new(format!("{}: {error}", path.display())))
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

    #[test]
    fn junit_rejects_malformed_and_truncated_xml() {
        for bad in [
            "",
            "   ",
            "not xml at all",
            "<html/>",
            "<testsuites><testsuite name=\"s\"><testcase name=\"a\" classname=\"c\">",
            "<testsuites><testsuite name=\"s\"></testsuites>",
            "<testsuites><testsuite name=\"s\"><testcase name=\"a\"></testcase></testsuite></testsuites>trailing",
            "<testsuites><testsuite name=\"s\"><testcase name=\"a\" bad=\"&unknown;\"/></testsuite></testsuites>",
            "<testsuites><testsuite name=\"s\"><testcase classname=\"c\"/></testsuite></testsuites>",
        ] {
            assert!(parse_junit(bad).is_err(), "expected error for {bad}");
        }
        assert!(
            parse_junit("<testsuite name=\"s\"><testcase name=\"a\" classname=\"c\"/></testsuite>")
                .is_ok()
        );
    }

    #[test]
    fn sarif_rejects_failed_invocations_and_resolves_rule_severities() {
        let failed_inv: Value = serde_json::from_str(
            r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"clippy"}},"invocations":[{"executionSuccessful":false}],"results":[]}]}"#,
        )
        .unwrap();
        assert!(parse_sarif(&failed_inv).is_err());

        let missing_exec: Value = serde_json::from_str(
            r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"clippy"}},"invocations":[{}],"results":[]}]}"#,
        )
        .unwrap();
        assert!(parse_sarif(&missing_exec).is_err());

        let ok_inv: Value = serde_json::from_str(
            r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"clippy"}},"invocations":[{"executionSuccessful":true}],"results":[]}]}"#,
        )
        .unwrap();
        assert!(parse_sarif(&ok_inv).unwrap().is_empty());

        let rule_sev: Value = serde_json::from_str(
            r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"eslint","rules":[
              {"id":"no-eval","defaultConfiguration":{"level":"error"}},
              {"id":"no-unused","defaultConfiguration":{"level":"note"}}
            ]},"extensions":[{"name":"ext","rules":[{"id":"ext-err","defaultConfiguration":{"level":"error"}}]}]},"results":[
              {"ruleId":"no-eval","message":{"text":"e1"}},
              {"ruleIndex":1,"message":{"text":"e2"}},
              {"ruleId":"no-eval","level":"warning","message":{"text":"e3"}},
              {"ruleId":"no-eval","kind":"pass","message":{"text":"e4"}},
              {"rule":{"index":0,"toolComponent":{"index":0}},"message":{"text":"e5"}}
            ]}]}"#,
        )
        .unwrap();
        let parsed = parse_sarif(&rule_sev).unwrap();
        assert_eq!(
            parsed.iter().map(|r| r.level.as_str()).collect::<Vec<_>>(),
            ["error", "note", "warning", "none", "error"]
        );
    }

    #[test]
    fn mutation_rejects_malformed_and_incomplete_reports() {
        for bad in [
            "{",
            r#"{"files":{}}"#,
            r#"{"schemaVersion":"9","files":{}}"#,
            r#"{"schemaVersion":"2","files":{"a.rs":{"mutants":[{"mutatorName":"x","status":"Pending","location":{"start":{"line":1}}}]}}}"#,
            r#"{"schemaVersion":"2","files":{"a.rs":{"mutants":[{"mutatorName":"x","status":"Bogus","location":{"start":{"line":1}}}]}}}"#,
            r#"{"schemaVersion":"2","files":{"a.rs":{"mutants":[{"mutatorName":"x","status":"Killed","location":{"start":{"line":0}}}]}}}"#,
            r#"{"schemaVersion":"2","files":{"a.rs":{"mutants":[{"mutatorName":"","status":"Killed","location":{"start":{"line":1}}}]}}}"#,
        ] {
            assert!(parse_mutation(bad).is_err(), "expected error for {bad}");
        }
    }
}
