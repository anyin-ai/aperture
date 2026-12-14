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

struct SuiteCounts {
    tag: String,
    declared_tests: Option<usize>,
    declared_failures: usize,
    declared_errors: usize,
    declared_skipped: Option<usize>,
    parsed_cases: usize,
    failure_cases: usize,
    error_cases: usize,
    skipped_cases: usize,
}

fn validate_suite_counts(counts: &SuiteCounts) -> std::result::Result<(), String> {
    if let Some(declared_tests) = counts.declared_tests
        && counts.parsed_cases != declared_tests
    {
        return Err(format!(
            "JUnit <{}> declares {} test(s), but {} testcase(s) were parsed",
            counts.tag, declared_tests, counts.parsed_cases
        ));
    }
    if counts.failure_cases < counts.declared_failures {
        return Err(format!(
            "JUnit <{}> declares {} failure(s), but only {} testcase(s) with <failure> were parsed",
            counts.tag, counts.declared_failures, counts.failure_cases
        ));
    }
    if counts.error_cases < counts.declared_errors {
        return Err(format!(
            "JUnit <{}> declares {} error(s), but only {} testcase(s) with <error> were parsed",
            counts.tag, counts.declared_errors, counts.error_cases
        ));
    }
    if let Some(declared_skipped) = counts.declared_skipped
        && counts.skipped_cases != declared_skipped
    {
        return Err(format!(
            "JUnit <{}> declares {} skipped test(s), but {} skipped testcase(s) were parsed",
            counts.tag, declared_skipped, counts.skipped_cases
        ));
    }
    Ok(())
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
    let mut current_has_failure = false;
    let mut current_has_error = false;
    let mut stack: Vec<String> = Vec::new();
    let mut suite_stack: Vec<SuiteCounts> = Vec::new();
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
                    if let Some(suite) = suite_stack.last_mut() {
                        suite.parsed_cases += 1;
                        if current_has_failure {
                            suite.failure_cases += 1;
                        }
                        if current_has_error {
                            suite.error_cases += 1;
                        }
                        if matches!(case.result, CaseResult::Skipped) {
                            suite.skipped_cases += 1;
                        }
                    }
                    current_has_failure = false;
                    current_has_error = false;
                    cases.push(case);
                } else if matches!(tag, "testsuites" | "testsuite")
                    && let Some(counts) = suite_stack.pop()
                {
                    validate_suite_counts(&counts)?;
                    if let Some(parent) = suite_stack.last_mut() {
                        parent.parsed_cases += counts.parsed_cases;
                        parent.failure_cases += counts.failure_cases;
                        parent.error_cases += counts.error_cases;
                        parent.skipped_cases += counts.skipped_cases;
                    }
                }
                (None, false)
            }
            Event::Eof => break,
            Event::Text(text) if stack.is_empty() => {
                if !text
                    .as_ref()
                    .bytes()
                    .all(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
                {
                    return Err("unexpected text outside JUnit root element".to_owned());
                }
                (None, false)
            }
            Event::Comment(_) | Event::Decl(_) | Event::PI(_) | Event::DocType(_) => (None, false),
            _ if stack.is_empty() => {
                return Err("unexpected content outside JUnit root element".to_owned());
            }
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
            "testsuites" | "testsuite" => {
                let parse_optional_count =
                    |key: &str| -> std::result::Result<Option<usize>, String> {
                        match attrs.iter().find(|(k, _)| k == key) {
                            None => Ok(None),
                            Some((_, raw)) => raw.trim().parse::<usize>().map(Some).map_err(|_| {
                                format!("invalid JUnit <{tag}> `{key}` attribute {raw:?}")
                            }),
                        }
                    };
                let counts = SuiteCounts {
                    tag: tag.to_owned(),
                    declared_tests: parse_optional_count("tests")?,
                    declared_failures: parse_optional_count("failures")?.unwrap_or(0),
                    declared_errors: parse_optional_count("errors")?.unwrap_or(0),
                    declared_skipped: parse_optional_count("skipped")?,
                    parsed_cases: 0,
                    failure_cases: 0,
                    error_cases: 0,
                    skipped_cases: 0,
                };
                if empty {
                    validate_suite_counts(&counts)?;
                } else {
                    suite_stack.push(counts);
                }
            }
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
                    if let Some(suite) = suite_stack.last_mut() {
                        suite.parsed_cases += 1;
                    }
                    cases.push(case);
                } else {
                    current_has_failure = false;
                    current_has_error = false;
                    current = Some(case);
                }
            }
            "failure" => {
                if let Some(case) = current.as_mut() {
                    current_has_failure = true;
                    case.result = CaseResult::Failed(attribute("message"));
                }
            }
            "error" => {
                if let Some(case) = current.as_mut() {
                    current_has_error = true;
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SarifComponent {
    Driver,
    Extension(usize),
}

#[derive(Debug, Clone, Copy)]
struct ResolvedSarifRule<'a> {
    component: SarifComponent,
    index: usize,
    rule: &'a Value,
}

#[derive(Debug, Clone)]
struct SarifRuleOverride<'a> {
    component: SarifComponent,
    resolved: Option<(SarifComponent, usize)>,
    id: Option<&'a str>,
    guid: Option<&'a str>,
    level: Option<&'a str>,
}

fn resolve_sarif_component<'a>(
    tc_val: Option<&Value>,
    driver: &'a serde_json::Map<String, Value>,
    driver_rules: &'a [Value],
    extensions: &'a [(Option<&'a str>, &'a [Value])],
    context: &str,
) -> std::result::Result<(SarifComponent, &'a [Value]), String> {
    let Some(tc_val) = tc_val else {
        return Ok((SarifComponent::Driver, driver_rules));
    };
    let tc = tc_val
        .as_object()
        .ok_or_else(|| format!("{context}.toolComponent must be an object"))?;
    if let Some(idx_val) = tc.get("index") {
        let idx = idx_val
            .as_i64()
            .ok_or_else(|| format!("{context}.toolComponent.index must be an integer"))?;
        if idx < 0 {
            return Ok((SarifComponent::Driver, driver_rules));
        }
        let ext_idx = idx as usize;
        let rules = extensions
            .get(ext_idx)
            .map(|(_, rules)| *rules)
            .ok_or_else(|| format!("{context}.toolComponent.index {ext_idx} is out of bounds"))?;
        return Ok((SarifComponent::Extension(ext_idx), rules));
    }
    if let Some(guid_val) = tc.get("guid") {
        let guid = guid_val
            .as_str()
            .ok_or_else(|| format!("{context}.toolComponent.guid must be a string"))?;
        let mut matched: Option<(SarifComponent, &'a [Value])> = None;
        if driver.get("guid").and_then(Value::as_str) == Some(guid) {
            matched = Some((SarifComponent::Driver, driver_rules));
        }
        for (ext_idx, (ext_guid, ext_rules)) in extensions.iter().enumerate() {
            if *ext_guid == Some(guid) {
                if matched.is_some() {
                    return Err(format!(
                        "{context}.toolComponent.guid {guid:?} matches multiple tool components"
                    ));
                }
                matched = Some((SarifComponent::Extension(ext_idx), *ext_rules));
            }
        }
        return Ok(matched.unwrap_or((SarifComponent::Driver, &[])));
    }
    Ok((SarifComponent::Driver, driver_rules))
}

fn find_unique_rule<'a>(
    component: SarifComponent,
    rules: &'a [Value],
    field: &str,
    needle: &str,
    context: &str,
) -> std::result::Result<Option<ResolvedSarifRule<'a>>, String> {
    let mut matched = None;
    for (index, rule) in rules.iter().enumerate() {
        if rule.get(field).and_then(Value::as_str) == Some(needle) {
            if matched.is_some() {
                return Err(format!(
                    "{context} matches multiple SARIF rules with {field} {needle:?}"
                ));
            }
            matched = Some(ResolvedSarifRule {
                component,
                index,
                rule,
            });
        }
    }
    Ok(matched)
}

fn merge_resolved_rule<'a>(
    current: Option<ResolvedSarifRule<'a>>,
    candidate: Option<ResolvedSarifRule<'a>>,
    context: &str,
) -> std::result::Result<Option<ResolvedSarifRule<'a>>, String> {
    match (current, candidate) {
        (Some(a), Some(b)) if (a.component, a.index) != (b.component, b.index) => {
            Err(format!("{context} has inconsistent SARIF rule selectors"))
        }
        (Some(a), _) => Ok(Some(a)),
        (None, b) => Ok(b),
    }
}

fn check_resolved_rule_field(
    resolved: Option<ResolvedSarifRule<'_>>,
    field: &str,
    expected: &str,
    context: &str,
) -> std::result::Result<(), String> {
    if let Some(res) = resolved
        && res.rule.get(field).and_then(Value::as_str) != Some(expected)
    {
        return Err(format!(
            "{context} has inconsistent SARIF rule selectors: {field} {expected:?} does not match resolved rule"
        ));
    }
    Ok(())
}

fn resolve_descriptor_ref<'a>(
    rule_ref: &'a serde_json::Map<String, Value>,
    driver: &'a serde_json::Map<String, Value>,
    driver_rules: &'a [Value],
    extensions: &'a [(Option<&'a str>, &'a [Value])],
    context: &str,
) -> std::result::Result<(SarifComponent, Option<ResolvedSarifRule<'a>>), String> {
    let (component, rules) = resolve_sarif_component(
        rule_ref.get("toolComponent"),
        driver,
        driver_rules,
        extensions,
        context,
    )?;
    let mut resolved = None;
    if let Some(idx_val) = rule_ref.get("index") {
        let idx = idx_val
            .as_i64()
            .ok_or_else(|| format!("{context}.index must be an integer"))?;
        if idx >= 0 {
            let index = idx as usize;
            let rule = rules
                .get(index)
                .ok_or_else(|| format!("{context}.index {index} is out of bounds"))?;
            resolved = Some(ResolvedSarifRule {
                component,
                index,
                rule,
            });
        }
    }
    if let Some(guid_val) = rule_ref.get("guid") {
        let guid = guid_val
            .as_str()
            .ok_or_else(|| format!("{context}.guid must be a string"))?;
        let by_guid = find_unique_rule(component, rules, "guid", guid, context)?;
        resolved = merge_resolved_rule(resolved, by_guid, context)?;
        check_resolved_rule_field(resolved, "guid", guid, context)?;
    }
    if let Some(id_val) = rule_ref.get("id") {
        let id = id_val
            .as_str()
            .ok_or_else(|| format!("{context}.id must be a string"))?;
        if !id.is_empty() {
            let by_id = find_unique_rule(component, rules, "id", id, context)?;
            resolved = merge_resolved_rule(resolved, by_id, context)?;
            check_resolved_rule_field(resolved, "id", id, context)?;
        }
    }
    Ok((component, resolved))
}

fn resolve_sarif_rule<'a>(
    result: &'a serde_json::Map<String, Value>,
    driver: &'a serde_json::Map<String, Value>,
    driver_rules: &'a [Value],
    extensions: &'a [(Option<&'a str>, &'a [Value])],
    rule_id: &'a str,
    context: &str,
) -> std::result::Result<(SarifComponent, Option<ResolvedSarifRule<'a>>, &'a str), String> {
    let (component, rules, mut resolved, effective_rule_id) = if let Some(rule_ref_val) =
        result.get("rule")
    {
        let rule_ref = rule_ref_val
            .as_object()
            .ok_or_else(|| format!("{context}.rule must be an object"))?;
        let rule_ctx = format!("{context}.rule");
        let (component, resolved) =
            resolve_descriptor_ref(rule_ref, driver, driver_rules, extensions, &rule_ctx)?;
        let ref_id = rule_ref
            .get("id")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty());
        if !rule_id.is_empty()
            && let Some(ref_id) = ref_id
            && ref_id != rule_id
        {
            return Err(format!(
                "{context} has inconsistent SARIF rule selectors: ruleId {rule_id:?} disagrees with rule.id {ref_id:?}"
            ));
        }
        let effective_rule_id = if !rule_id.is_empty() {
            rule_id
        } else {
            ref_id.unwrap_or("")
        };
        let (_, rules) = resolve_sarif_component(
            rule_ref.get("toolComponent"),
            driver,
            driver_rules,
            extensions,
            &rule_ctx,
        )?;
        (component, rules, resolved, effective_rule_id)
    } else {
        (SarifComponent::Driver, driver_rules, None, rule_id)
    };
    if let Some(idx_val) = result.get("ruleIndex") {
        let idx = idx_val
            .as_i64()
            .ok_or_else(|| format!("{context}.ruleIndex must be an integer"))?;
        if idx >= 0 {
            let index = idx as usize;
            let rule = rules
                .get(index)
                .ok_or_else(|| format!("{context}.ruleIndex {index} is out of bounds"))?;
            let by_index = Some(ResolvedSarifRule {
                component,
                index,
                rule,
            });
            resolved = merge_resolved_rule(resolved, by_index, context)?;
        }
    }
    if !rule_id.is_empty() {
        let by_id = find_unique_rule(component, rules, "id", rule_id, context)?;
        resolved = merge_resolved_rule(resolved, by_id, context)?;
        check_resolved_rule_field(resolved, "id", rule_id, context)?;
    }
    Ok((component, resolved, effective_rule_id))
}

fn parse_invocation_overrides<'a>(
    inv: &'a serde_json::Map<String, Value>,
    driver: &'a serde_json::Map<String, Value>,
    driver_rules: &'a [Value],
    extensions: &'a [(Option<&'a str>, &'a [Value])],
    context: &str,
) -> std::result::Result<Vec<SarifRuleOverride<'a>>, String> {
    let Some(overrides_val) = inv.get("ruleConfigurationOverrides") else {
        return Ok(Vec::new());
    };
    let overrides_arr = overrides_val
        .as_array()
        .ok_or_else(|| format!("{context}.ruleConfigurationOverrides must be an array"))?;
    let mut overrides = Vec::with_capacity(overrides_arr.len());
    for (ov_index, ov_val) in overrides_arr.iter().enumerate() {
        let ov_ctx = format!("{context}.ruleConfigurationOverrides[{ov_index}]");
        let ov = ov_val
            .as_object()
            .ok_or_else(|| format!("{ov_ctx} must be an object"))?;
        let desc = ov
            .get("descriptor")
            .and_then(Value::as_object)
            .ok_or_else(|| format!("{ov_ctx}.descriptor must be an object"))?;
        let config = ov
            .get("configuration")
            .and_then(Value::as_object)
            .ok_or_else(|| format!("{ov_ctx}.configuration must be an object"))?;
        let level = match config.get("level") {
            None => None,
            Some(val) => {
                let level = val
                    .as_str()
                    .ok_or_else(|| format!("{ov_ctx}.configuration.level must be a string"))?;
                validate_sarif_level(level, &format!("{ov_ctx}.configuration.level"))?;
                Some(level)
            }
        };
        let (component, resolved) = resolve_descriptor_ref(
            desc,
            driver,
            driver_rules,
            extensions,
            &format!("{ov_ctx}.descriptor"),
        )?;
        let id = desc.get("id").and_then(Value::as_str);
        let guid = desc.get("guid").and_then(Value::as_str);
        overrides.push(SarifRuleOverride {
            component,
            resolved: resolved.map(|r| (r.component, r.index)),
            id,
            guid,
            level,
        });
    }
    Ok(overrides)
}

fn match_invocation_override<'a>(
    overrides: &[SarifRuleOverride<'a>],
    component: SarifComponent,
    resolved: Option<ResolvedSarifRule<'a>>,
    rule_id: &str,
    rule_guid: Option<&str>,
    context: &str,
) -> std::result::Result<Option<&'a str>, String> {
    let mut matched: Option<Option<&'a str>> = None;
    for ov in overrides {
        let is_match = match (resolved, ov.resolved) {
            (Some(res), Some(ov_res)) => (res.component, res.index) == ov_res,
            (None, None) if ov.component == component => {
                (ov.guid.is_some() && ov.guid == rule_guid)
                    || (!rule_id.is_empty() && ov.id == Some(rule_id))
            }
            _ => false,
        };
        if is_match {
            if matched.is_some() {
                return Err(format!(
                    "{context} matches multiple ruleConfigurationOverrides in the same invocation"
                ));
            }
            matched = Some(ov.level);
        }
    }
    Ok(matched.flatten())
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
        let mut invocation_overrides: Vec<Vec<SarifRuleOverride<'_>>> = Vec::new();
        if let Some(invocations_val) = run.get("invocations") {
            let invocations = invocations_val
                .as_array()
                .ok_or_else(|| format!("`runs[{run_index}].invocations` must be an array"))?;
            for (inv_index, inv_val) in invocations.iter().enumerate() {
                let inv_ctx = format!("`runs[{run_index}].invocations[{inv_index}]`");
                let inv = inv_val
                    .as_object()
                    .ok_or_else(|| format!("{inv_ctx} must be an object"))?;
                let succeeded = inv
                    .get("executionSuccessful")
                    .and_then(Value::as_bool)
                    .ok_or_else(|| format!("{inv_ctx}.executionSuccessful must be a boolean"))?;
                if !succeeded {
                    return Err(format!("{inv_ctx} failed (executionSuccessful: false)"));
                }
                invocation_overrides.push(parse_invocation_overrides(
                    inv,
                    driver,
                    driver_rules,
                    &extensions,
                    &inv_ctx,
                )?);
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
            let invocation_index = match result.get("provenance") {
                None => None,
                Some(prov_val) => {
                    let prov = prov_val
                        .as_object()
                        .ok_or_else(|| format!("{context}.provenance must be an object"))?;
                    match prov.get("invocationIndex") {
                        None => None,
                        Some(idx_val) => {
                            let idx = idx_val.as_i64().ok_or_else(|| {
                                format!("{context}.provenance.invocationIndex must be an integer")
                            })?;
                            if idx < 0 {
                                None
                            } else {
                                let idx = idx as usize;
                                if idx >= invocation_overrides.len() {
                                    return Err(format!(
                                        "{context}.provenance.invocationIndex {idx} is out of bounds"
                                    ));
                                }
                                Some(idx)
                            }
                        }
                    }
                }
            };
            let (resolved_component, resolved_rule, effective_rule_id) =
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
                None => {
                    let rule_guid = result
                        .get("rule")
                        .and_then(Value::as_object)
                        .and_then(|r| r.get("guid"))
                        .and_then(Value::as_str);
                    let override_level = if let Some(inv_idx) = invocation_index {
                        match_invocation_override(
                            &invocation_overrides[inv_idx],
                            resolved_component,
                            resolved_rule,
                            effective_rule_id,
                            rule_guid,
                            &context,
                        )?
                    } else if invocation_overrides.len() == 1 {
                        match_invocation_override(
                            &invocation_overrides[0],
                            resolved_component,
                            resolved_rule,
                            effective_rule_id,
                            rule_guid,
                            &context,
                        )?
                    } else if invocation_overrides.len() > 1 {
                        for inv_ov in &invocation_overrides {
                            if match_invocation_override(
                                inv_ov,
                                resolved_component,
                                resolved_rule,
                                effective_rule_id,
                                rule_guid,
                                &context,
                            )?
                            .is_some()
                            {
                                return Err(format!(
                                    "{context} omits provenance.invocationIndex across multiple invocations with ruleConfigurationOverrides"
                                ));
                            }
                        }
                        None
                    } else {
                        None
                    };
                    if let Some(level) = override_level {
                        level
                    } else if let Some(rule_obj) = resolved_rule {
                        sarif_rule_level(rule_obj.rule, &context)?.unwrap_or("warning")
                    } else {
                        "warning"
                    }
                }
            };
            let rule = if !effective_rule_id.is_empty() {
                effective_rule_id
            } else {
                resolved_rule
                    .and_then(|r| r.rule.get("id"))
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

fn is_supported_mutation_schema_version(version: &str) -> bool {
    let mut parts = version.split('.');
    let Some(major) = parts.next() else {
        return false;
    };
    if !matches!(major, "1" | "2") {
        return false;
    }
    let mut count = 0usize;
    for part in parts {
        count += 1;
        if count > 2 {
            return false;
        }
        let valid_part = part == "0"
            || (!part.is_empty()
                && !part.starts_with('0')
                && part.bytes().all(|b| b.is_ascii_digit()));
        if !valid_part {
            return false;
        }
    }
    true
}

pub fn parse_mutation(text: &str) -> std::result::Result<MutationReport, String> {
    let report: MutationReport = serde_json::from_str(text).map_err(|error| error.to_string())?;
    if !is_supported_mutation_schema_version(&report.schema_version) {
        return Err(format!(
            "unsupported mutation report schemaVersion {:?}; expected major version 1 or 2",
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
        assert!(
            parse_junit(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!-- start --><testsuite name=\"s\"><testcase name=\"a\" classname=\"c\"/></testsuite><!-- end -->"
            )
            .is_ok()
        );
        for bad_outer in [
            "<testsuite><testcase name=\"ok\"/></testsuite>invalid<!-- end -->",
            "<!-- start -->invalid<testsuite><testcase name=\"ok\"/></testsuite>",
        ] {
            assert!(
                parse_junit(bad_outer).is_err(),
                "expected error for {bad_outer}"
            );
        }
    }

    #[test]
    fn junit_rejects_unaccounted_suite_failures_and_errors() {
        for bad in [
            r#"<testsuite name="s" errors="1"><testcase name="ok"/></testsuite>"#,
            r#"<testsuite name="s" failures="1"><testcase name="ok"/></testsuite>"#,
            r#"<testsuite name="s" errors="1"><testcase name="a"><failure message="x"/></testcase></testsuite>"#,
            r#"<testsuite name="s" failures="1"><testcase name="a"><error message="x"/></testcase></testsuite>"#,
            r#"<testsuite name="s" failures="1" errors="1"><testcase name="a"><failure message="x"/></testcase></testsuite>"#,
            r#"<testsuite name="s" errors="1"/>"#,
            r#"<testsuites errors="1"><testsuite name="s"><testcase name="ok"/></testsuite></testsuites>"#,
            r#"<testsuites errors="1"><testsuite name="s" failures="1"><testcase name="a"><failure message="x"/></testcase></testsuite></testsuites>"#,
            r#"<testsuite name="s" errors="abc"><testcase name="ok"/></testsuite>"#,
            r#"<testsuite name="s" failures="-1"><testcase name="ok"/></testsuite>"#,
        ] {
            assert!(parse_junit(bad).is_err(), "expected error for {bad}");
        }

        for good in [
            r#"<testsuite name="s"><testcase name="ok"/></testsuite>"#,
            r#"<testsuite name="s" failures="0" errors="0"><testcase name="ok"/></testsuite>"#,
            r#"<testsuite name="s" errors="1"><testcase name="a"><error message="boom"/></testcase></testsuite>"#,
            r#"<testsuites failures="1" errors="1"><testsuite name="s" failures="1" errors="1"><testcase name="a"><failure message="f"/></testcase><testcase name="b"><error message="e"/></testcase></testsuite></testsuites>"#,
        ] {
            assert!(parse_junit(good).is_ok(), "expected ok for {good}");
        }
    }

    #[test]
    fn junit_validates_declared_test_counts() {
        for bad in [
            r#"<testsuite name="s" tests="2"><testcase name="a"/></testsuite>"#,
            r#"<testsuite name="s" tests="0"><testcase name="a"/></testsuite>"#,
            r#"<testsuite name="s" tests="1"/>"#,
            r#"<testsuites tests="3"><testsuite name="s1" tests="1"><testcase name="a"/></testsuite><testsuite name="s2" tests="1"><testcase name="b"/></testsuite></testsuites>"#,
            r#"<testsuite name="s" tests="abc"><testcase name="a"/></testsuite>"#,
            r#"<testsuite name="s" tests="-1"><testcase name="a"/></testsuite>"#,
        ] {
            assert!(parse_junit(bad).is_err(), "expected error for {bad}");
        }

        for good in [
            r#"<testsuite name="s" tests="0"/>"#,
            r#"<testsuite name="s" tests="2"><testcase name="a"/><testcase name="b"><skipped/></testcase></testsuite>"#,
            r#"<testsuites tests="3"><testsuite name="s1" tests="1"><testcase name="a"/></testsuite><testsuite name="s2" tests="2"><testcase name="b"><skipped/></testcase><testcase name="c"><failure message="x"/></testcase></testsuite></testsuites>"#,
            r#"<testsuites><testsuite name="s"><testcase name="a"/></testsuite></testsuites>"#,
        ] {
            assert!(parse_junit(good).is_ok(), "expected ok for {good}");
        }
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
    fn sarif_resolves_descriptor_guid_and_rejects_ambiguous_references() {
        let by_guid: Value = serde_json::from_str(
            r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"eslint","guid":"11111111-1111-1111-1111-111111111111","rules":[
              {"id":"no-eval","guid":"aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa","defaultConfiguration":{"level":"error"}}
            ]},"extensions":[{"name":"ext","guid":"22222222-2222-2222-2222-222222222222","rules":[
              {"id":"ext-err","guid":"bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb","defaultConfiguration":{"level":"error"}}
            ]}]},"results":[
              {"rule":{"guid":"aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa"},"message":{"text":"e1"}},
              {"rule":{"guid":"bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb","toolComponent":{"guid":"22222222-2222-2222-2222-222222222222"}},"message":{"text":"e2"}}
            ]}]}"#,
        )
        .unwrap();
        let parsed = parse_sarif(&by_guid).unwrap();
        assert_eq!(parsed[0].level, "error");
        assert_eq!(parsed[0].rule, "no-eval");
        assert_eq!(parsed[1].level, "error");
        assert_eq!(parsed[1].rule, "ext-err");

        for ambiguous in [
            r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"x","rules":[
              {"id":"r1","guid":"aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa","defaultConfiguration":{"level":"error"}},
              {"id":"r2","guid":"aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa","defaultConfiguration":{"level":"warning"}}
            ]}},"results":[{"rule":{"guid":"aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa"},"message":{"text":"m"}}]}]}"#,
            r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"x","rules":[
              {"id":"dup","defaultConfiguration":{"level":"error"}},
              {"id":"dup","defaultConfiguration":{"level":"warning"}}
            ]}},"results":[{"ruleId":"dup","message":{"text":"m"}}]}]}"#,
            r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"x"},"extensions":[
              {"name":"e1","guid":"22222222-2222-2222-2222-222222222222","rules":[{"id":"r","defaultConfiguration":{"level":"error"}}]},
              {"name":"e2","guid":"22222222-2222-2222-2222-222222222222","rules":[{"id":"r","defaultConfiguration":{"level":"warning"}}]}
            ]},"results":[{"rule":{"id":"r","toolComponent":{"guid":"22222222-2222-2222-2222-222222222222"}},"message":{"text":"m"}}]}]}"#,
        ] {
            let v: Value = serde_json::from_str(ambiguous).unwrap();
            assert!(parse_sarif(&v).is_err(), "expected error for {ambiguous}");
        }
    }

    #[test]
    fn sarif_applies_invocation_rule_configuration_overrides() {
        let single_inv: Value = serde_json::from_str(
            r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"eslint","rules":[
              {"id":"no-eval","defaultConfiguration":{"level":"warning"}}
            ]}},"invocations":[{"executionSuccessful":true,"ruleConfigurationOverrides":[
              {"descriptor":{"id":"no-eval"},"configuration":{"level":"error"}}
            ]}],"results":[
              {"ruleId":"no-eval","message":{"text":"overridden"}},
              {"ruleId":"no-eval","level":"note","message":{"text":"explicit"}}
            ]}]}"#,
        )
        .unwrap();
        let parsed = parse_sarif(&single_inv).unwrap();
        assert_eq!(parsed[0].level, "error");
        assert_eq!(parsed[1].level, "note");

        let multi_inv: Value = serde_json::from_str(
            r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"eslint","rules":[
              {"id":"no-eval","defaultConfiguration":{"level":"warning"}}
            ]}},"invocations":[
              {"executionSuccessful":true},
              {"executionSuccessful":true,"ruleConfigurationOverrides":[
                {"descriptor":{"index":0},"configuration":{"level":"error"}}
              ]}
            ],"results":[
              {"ruleId":"no-eval","provenance":{"invocationIndex":0},"message":{"text":"inv0"}},
              {"ruleId":"no-eval","provenance":{"invocationIndex":1},"message":{"text":"inv1"}}
            ]}]}"#,
        )
        .unwrap();
        let parsed = parse_sarif(&multi_inv).unwrap();
        assert_eq!(parsed[0].level, "warning");
        assert_eq!(parsed[1].level, "error");

        let ambiguous_inv: Value = serde_json::from_str(
            r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"eslint","rules":[
              {"id":"no-eval","defaultConfiguration":{"level":"warning"}}
            ]}},"invocations":[
              {"executionSuccessful":true},
              {"executionSuccessful":true,"ruleConfigurationOverrides":[
                {"descriptor":{"id":"no-eval"},"configuration":{"level":"error"}}
              ]}
            ],"results":[
              {"ruleId":"no-eval","message":{"text":"missing provenance"}}
            ]}]}"#,
        )
        .unwrap();
        assert!(parse_sarif(&ambiguous_inv).is_err());

        let oob_inv: Value = serde_json::from_str(
            r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"eslint"}},"invocations":[
              {"executionSuccessful":true}
            ],"results":[
              {"ruleId":"no-eval","provenance":{"invocationIndex":5},"message":{"text":"oob"}}
            ]}]}"#,
        )
        .unwrap();
        assert!(parse_sarif(&oob_inv).is_err());
    }

    #[test]
    fn sarif_rejects_out_of_range_rule_and_component_indexes() {
        for bad in [
            r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"eslint","rules":[{"id":"r0","defaultConfiguration":{"level":"error"}}]}},"results":[{"ruleIndex":1,"message":{"text":"stale"}}]}]}"#,
            r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"eslint","rules":[{"id":"r0","defaultConfiguration":{"level":"error"}}]}},"results":[{"rule":{"index":1},"message":{"text":"stale"}}]}]}"#,
            r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"eslint"},"extensions":[{"name":"ext","rules":[{"id":"e0","defaultConfiguration":{"level":"error"}}]}]},"results":[{"rule":{"index":0,"toolComponent":{"index":1}},"message":{"text":"stale ext"}}]}]}"#,
            r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"eslint"},"extensions":[{"name":"ext","rules":[{"id":"e0","defaultConfiguration":{"level":"error"}}]}]},"results":[{"rule":{"index":1,"toolComponent":{"index":0}},"message":{"text":"stale ext rule"}}]}]}"#,
            r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"eslint","rules":[{"id":"r0","defaultConfiguration":{"level":"warning"}},{"id":"r1","defaultConfiguration":{"level":"warning"}}]},"extensions":[{"name":"ext","rules":[{"id":"e0","defaultConfiguration":{"level":"error"}}]}]},"results":[{"ruleIndex":1,"rule":{"toolComponent":{"index":0}},"message":{"text":"oob inherited ext rule"}}]}]}"#,
        ] {
            let v: Value = serde_json::from_str(bad).unwrap();
            assert!(parse_sarif(&v).is_err(), "expected error for {bad}");
        }

        let inherited_ext: Value = serde_json::from_str(
            r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"eslint"},"extensions":[{"name":"ext","rules":[{"id":"e0","defaultConfiguration":{"level":"error"}}]}]},"results":[{"ruleIndex":0,"rule":{"toolComponent":{"index":0}},"message":{"text":"inherited ext rule"}}]}]}"#,
        )
        .unwrap();
        let parsed_ext = parse_sarif(&inherited_ext).unwrap();
        assert_eq!(parsed_ext.len(), 1);
        assert_eq!(parsed_ext[0].level, "error");
        assert_eq!(parsed_ext[0].rule, "e0");

        let valid: Value = serde_json::from_str(
            r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"eslint","rules":[{"id":"r0","defaultConfiguration":{"level":"error"}}]},"extensions":[{"name":"ext","rules":[{"id":"e0","defaultConfiguration":{"level":"error"}}]}]},"results":[
              {"ruleIndex":-1,"ruleId":"unindexed","message":{"text":"default warning"}},
              {"rule":{"index":-1,"toolComponent":{"index":-1}},"ruleId":"unindexed","message":{"text":"default warning 2"}},
              {"ruleIndex":0,"message":{"text":"driver rule"}},
              {"rule":{"index":0,"toolComponent":{"index":0}},"message":{"text":"ext rule"}}
            ]}]}"#,
        )
        .unwrap();
        let parsed = parse_sarif(&valid).unwrap();
        assert_eq!(
            parsed.iter().map(|r| r.level.as_str()).collect::<Vec<_>>(),
            ["warning", "warning", "error", "error"]
        );
    }

    #[test]
    fn sarif_rejects_inconsistent_rule_selectors() {
        let rules = r#"[{"id":"no-eval","guid":"aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa","defaultConfiguration":{"level":"error"}},{"id":"style","guid":"bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb","defaultConfiguration":{"level":"warning"}}]"#;
        for result_json in [
            r#"{"ruleId":"no-eval","ruleIndex":1,"message":{"text":"m"}}"#,
            r#"{"ruleId":"unknown","ruleIndex":1,"message":{"text":"m"}}"#,
            r#"{"rule":{"id":"no-eval","index":1},"message":{"text":"m"}}"#,
            r#"{"rule":{"guid":"aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa","index":1},"message":{"text":"m"}}"#,
            r#"{"rule":{"guid":"aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa","id":"style"},"message":{"text":"m"}}"#,
            r#"{"rule":{"index":0},"ruleIndex":1,"message":{"text":"m"}}"#,
            r#"{"rule":{"index":1},"ruleId":"no-eval","message":{"text":"m"}}"#,
        ] {
            let doc = format!(
                r#"{{"version":"2.1.0","runs":[{{"tool":{{"driver":{{"name":"eslint","rules":{rules}}}}},"results":[{result_json}]}}]}}"#
            );
            let v: Value = serde_json::from_str(&doc).unwrap();
            assert!(
                parse_sarif(&v).is_err(),
                "expected error for inconsistent selector {result_json}"
            );
        }

        let no_rules_mismatch: Value = serde_json::from_str(
            r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"eslint"}},"results":[{"ruleId":"no-eval","rule":{"id":"style"},"message":{"text":"m"}}]}]}"#,
        )
        .unwrap();
        assert!(parse_sarif(&no_rules_mismatch).is_err());

        let override_mismatch: Value = serde_json::from_str(&format!(
            r#"{{"version":"2.1.0","runs":[{{"tool":{{"driver":{{"name":"eslint","rules":{rules}}}}},"invocations":[{{"executionSuccessful":true,"ruleConfigurationOverrides":[{{"descriptor":{{"id":"no-eval","index":1}},"configuration":{{"level":"error"}}}}]}}],"results":[]}}]}}"#
        ))
        .unwrap();
        assert!(parse_sarif(&override_mismatch).is_err());

        let consistent: Value = serde_json::from_str(&format!(
            r#"{{"version":"2.1.0","runs":[{{"tool":{{"driver":{{"name":"eslint","rules":{rules}}}}},"results":[
              {{"ruleId":"no-eval","ruleIndex":0,"message":{{"text":"m1"}}}},
              {{"ruleId":"no-eval","ruleIndex":0,"rule":{{"id":"no-eval","guid":"aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa","index":0}},"message":{{"text":"m2"}}}}
            ]}}]}}"#
        ))
        .unwrap();
        let parsed = parse_sarif(&consistent).unwrap();
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].level, "error");
        assert_eq!(parsed[0].rule, "no-eval");
        assert_eq!(parsed[1].level, "error");
        assert_eq!(parsed[1].rule, "no-eval");
    }

    #[test]
    fn junit_validates_declared_skipped_counts() {
        for bad in [
            r#"<testsuite tests="1" skipped="1"><testcase name="example"/></testsuite>"#,
            r#"<testsuite tests="1" skipped="0"><testcase name="example"><skipped/></testcase></testsuite>"#,
            r#"<testsuite name="s" skipped="1"/>"#,
            r#"<testsuites tests="2" skipped="1"><testsuite name="s1" tests="1"><testcase name="a"/></testsuite><testsuite name="s2" tests="1"><testcase name="b"/></testsuite></testsuites>"#,
            r#"<testsuite name="s" skipped="abc"><testcase name="a"/></testsuite>"#,
            r#"<testsuite name="s" skipped="-1"><testcase name="a"/></testsuite>"#,
        ] {
            assert!(parse_junit(bad).is_err(), "expected error for {bad}");
        }

        for good in [
            r#"<testsuite name="s" skipped="0"/>"#,
            r#"<testsuites id="" name="" tests="2" failures="0" skipped="1" errors="0"><testsuite name="spec.ts" tests="2" failures="0" skipped="1" errors="0"><testcase name="a" classname="spec.ts"/><testcase name="b" classname="spec.ts"><skipped/></testcase></testsuite></testsuites>"#,
            r#"<testsuites><testsuite name="s1" tests="1"><testcase name="a"/></testsuite><testsuite name="s2" tests="1" skipped="1"><testcase name="b"><skipped/></testcase></testsuite></testsuites>"#,
            r#"<testsuites tests="2" skipped="1"><testsuite name="s1" tests="1"><testcase name="a"/></testsuite><testsuite name="s2" tests="1"><testcase name="b"><skipped/></testcase></testsuite></testsuites>"#,
        ] {
            assert!(parse_junit(good).is_ok(), "expected ok for {good}");
        }
    }

    #[test]
    fn sarif_preserves_nested_rule_id_without_rule_table() {
        let with_override: Value = serde_json::from_str(
            r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"eslint"}},"invocations":[{"executionSuccessful":true,"ruleConfigurationOverrides":[
              {"descriptor":{"id":"R"},"configuration":{"level":"error"}}
            ]}],"results":[
              {"rule":{"id":"R"},"message":{"text":"nested rule id"}}
            ]}]}"#,
        )
        .unwrap();
        let parsed = parse_sarif(&with_override).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].level, "error");
        assert_eq!(parsed[0].rule, "R");

        let without_override: Value = serde_json::from_str(
            r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"eslint"}},"results":[
              {"rule":{"id":"R"},"message":{"text":"nested rule id"}}
            ]}]}"#,
        )
        .unwrap();
        let parsed = parse_sarif(&without_override).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].level, "warning");
        assert_eq!(parsed[0].rule, "R");
    }

    #[test]
    fn mutation_rejects_malformed_and_incomplete_reports() {
        for bad in [
            "{",
            r#"{"files":{}}"#,
            r#"{"schemaVersion":"","files":{}}"#,
            r#"{"schemaVersion":"0","files":{}}"#,
            r#"{"schemaVersion":"3","files":{}}"#,
            r#"{"schemaVersion":"3.0","files":{}}"#,
            r#"{"schemaVersion":"9","files":{}}"#,
            r#"{"schemaVersion":"2.01","files":{}}"#,
            r#"{"schemaVersion":"2.","files":{}}"#,
            r#"{"schemaVersion":"2.0.0.0","files":{}}"#,
            r#"{"schemaVersion":"2.0-rc1","files":{}}"#,
            r#"{"schemaVersion":"2","files":{"a.rs":{"mutants":[{"mutatorName":"x","status":"Pending","location":{"start":{"line":1}}}]}}}"#,
            r#"{"schemaVersion":"2","files":{"a.rs":{"mutants":[{"mutatorName":"x","status":"Bogus","location":{"start":{"line":1}}}]}}}"#,
            r#"{"schemaVersion":"2","files":{"a.rs":{"mutants":[{"mutatorName":"x","status":"Killed","location":{"start":{"line":0}}}]}}}"#,
            r#"{"schemaVersion":"2","files":{"a.rs":{"mutants":[{"mutatorName":"","status":"Killed","location":{"start":{"line":1}}}]}}}"#,
        ] {
            assert!(parse_mutation(bad).is_err(), "expected error for {bad}");
        }
        for good in ["1", "2", "1.0", "2.0", "2.0.0", "1.12.3"] {
            let text = format!(r#"{{"schemaVersion":"{good}","files":{{}}}}"#);
            assert!(parse_mutation(&text).is_ok(), "expected ok for {good}");
        }
    }
}
