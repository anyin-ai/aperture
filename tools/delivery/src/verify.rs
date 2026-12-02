use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::acceptance;
use crate::anticheat::{self, ANTI_CHEAT};
use crate::check::{self, Checker};
use crate::error::{Error, Result};
use crate::git;
use crate::lock::Lock;
use crate::markdown::contains_exact;
use crate::red::RED;
use crate::repo::{self, Repo, SpecDir, State};
use crate::reports::{self, CaseResult};
use crate::role::{self, SEPARATION};
use crate::rules::{Globs, Thresholds};
use crate::spec::SpecDoc;

pub const SPEC_CHECK: &str = "spec-check";
pub const ACCEPTANCE_TESTS: &str = "acceptance";
pub const UNIT: &str = "unit";
pub const STATIC_ANALYSIS: &str = "static-analysis";
pub const MUTATION: &str = "mutation";

pub const CHECKS: [&str; 10] = [
    SPEC_CHECK,
    check::TRACE,
    check::INTEGRITY,
    RED,
    SEPARATION,
    ANTI_CHEAT,
    ACCEPTANCE_TESTS,
    UNIT,
    STATIC_ANALYSIS,
    MUTATION,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Pass,
    Fail,
    Skip,
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Pass => "pass",
            Self::Fail => "fail",
            Self::Skip => "skip",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Route {
    #[serde(rename = "SPEC")]
    Spec,
    #[serde(rename = "TEST")]
    Test,
    #[serde(rename = "IMPL")]
    Impl,
}

impl fmt::Display for Route {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Spec => "SPEC",
            Self::Test => "TEST",
            Self::Impl => "IMPL",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScenarioResult {
    pub scenario: String,
    pub file: Option<String>,
    pub result: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RetiredResult {
    pub scenario: String,
    pub retired_by: String,
    pub replacement: Option<String>,
    pub run: bool,
    pub result: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Survivor {
    pub file: String,
    pub line: usize,
    pub mutator: String,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub check: String,
    pub status: Status,
    pub metric: String,
    pub threshold: String,
    pub evidence: Vec<String>,
    pub rerun: String,
    pub route: Route,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scenarios: Vec<ScenarioResult>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub retired: Vec<RetiredResult>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub survivors: Vec<Survivor>,
}

impl Entry {
    fn new(check: &str, route: Route, rerun: String) -> Self {
        Self {
            check: check.to_owned(),
            status: Status::Pass,
            metric: String::new(),
            threshold: String::new(),
            evidence: Vec::new(),
            rerun,
            route,
            scenarios: Vec::new(),
            retired: Vec::new(),
            survivors: Vec::new(),
        }
    }

    fn measured(
        mut self,
        status: Status,
        metric: impl Into<String>,
        threshold: impl Into<String>,
    ) -> Self {
        self.status = status;
        self.metric = metric.into();
        self.threshold = threshold.into();
        self
    }

    fn with_evidence(mut self, evidence: Vec<String>) -> Self {
        self.evidence = evidence;
        self
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scorecard {
    pub spec: Option<String>,
    pub state: Option<String>,
    pub tier: Option<u8>,
    pub commit: String,
    pub base: String,
    pub environment: String,
    pub status: Status,
    pub entries: Vec<Entry>,
}

impl Scorecard {
    fn new(repo: &Repo, spec: Option<&SpecDir>, base: &str, entries: Vec<Entry>) -> Result<Self> {
        let status = if entries.iter().any(|entry| entry.status == Status::Fail) {
            Status::Fail
        } else {
            Status::Pass
        };
        Ok(Self {
            spec: spec.map(|spec| spec.name.clone()),
            state: spec.map(|spec| repo.state(spec).to_string()),
            tier: None,
            commit: git::resolve(&repo.root, "HEAD")?,
            base: base.to_owned(),
            environment: environment(),
            status,
            entries,
        })
    }

    pub fn entry(&self, check: &str) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.check == check)
    }

    pub fn path(spec: &SpecDir) -> String {
        spec.file("verification.json")
    }

    pub fn load(repo: &Repo, spec: &SpecDir) -> Result<Option<Self>> {
        let path = repo.path(&Self::path(spec));
        if !path.is_file() {
            return Ok(None);
        }
        serde_json::from_str(&crate::error::read(&path)?)
            .map(Some)
            .map_err(|error| Error::new(format!("{}: {error}", path.display())))
    }

    pub fn write(&self, repo: &Repo, spec: &SpecDir) -> Result<()> {
        let text =
            serde_json::to_string_pretty(self).map_err(|error| Error::new(error.to_string()))?;
        crate::error::write(&repo.path(&Self::path(spec)), &format!("{text}\n"))
    }
}

pub fn environment() -> String {
    let platform = format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH);
    match (
        std::env::var("GITHUB_ACTIONS").ok(),
        std::env::var("GITHUB_RUN_ID").ok(),
    ) {
        (Some(_), Some(run)) => format!("GitHub Actions run {run}, {platform}"),
        _ => format!("local, {platform}"),
    }
}

pub struct Options {
    pub base: Option<String>,
    pub reports: PathBuf,
}

impl Options {
    pub fn new(repo: &Repo, base: Option<String>, reports: Option<PathBuf>) -> Self {
        Self {
            base,
            reports: reports.unwrap_or_else(|| repo.path("reports")),
        }
    }
}

pub fn branch(repo: &Repo, options: &Options) -> Result<Scorecard> {
    let base = git::merge_base(&repo.root, options.base.as_deref())?;
    let entries = vec![anti_cheat(repo, &base)?];
    Scorecard::new(repo, None, &base, entries)
}

pub fn spec(repo: &Repo, spec: &SpecDir, options: &Options) -> Result<Scorecard> {
    let base = git::merge_base(&repo.root, options.base.as_deref())?;
    let doc = SpecDoc::load(repo, spec)?;
    let state = repo.state(spec);
    let thresholds = Thresholds::load(&repo.tooling)?;
    let report = Checker::new(repo)?.check(spec)?;
    let lock = Lock::load(repo, spec)?;
    let name = &spec.name;
    let findings = |checks: &[&str]| -> Vec<String> {
        report
            .findings
            .iter()
            .filter(|finding| checks.contains(&finding.check))
            .map(ToString::to_string)
            .collect()
    };
    let counted = |check: &str, route: Route, rerun: String, evidence: Vec<String>| {
        let status = if evidence.is_empty() {
            Status::Pass
        } else {
            Status::Fail
        };
        Entry::new(check, route, rerun)
            .measured(status, format!("{} findings", evidence.len()), "0 findings")
            .with_evidence(evidence)
    };
    let mut entries = vec![
        counted(
            SPEC_CHECK,
            Route::Spec,
            format!(
                "aperture dev spec check {name} --only {} --only {}",
                check::STRUCTURE,
                check::GLOSSARY
            ),
            findings(&[check::STRUCTURE, check::GLOSSARY]),
        ),
        counted(
            check::TRACE,
            Route::Test,
            format!("aperture dev spec check {name} --only {}", check::TRACE),
            findings(&[check::TRACE]),
        ),
        counted(
            check::INTEGRITY,
            Route::Test,
            format!("aperture dev spec check {name} --only {}", check::INTEGRITY),
            findings(&[check::INTEGRITY]),
        ),
    ];
    if state == State::Approved {
        for entry in &mut entries[1..] {
            entry.metric = format!("state approved; {}", entry.metric);
        }
    }
    entries.push(red_proof(spec, lock.as_ref()));
    let roles = role::check(repo, Some(&base))?;
    entries.push(counted(
        SEPARATION,
        Route::Impl,
        format!("aperture dev role check --base {base}"),
        roles.findings.iter().map(ToString::to_string).collect(),
    ));
    entries.push(anti_cheat(repo, &base)?);
    entries.push(acceptance_tests(repo, spec, &doc, state, &options.reports)?);
    entries.push(unit(&options.reports)?);
    entries.push(static_analysis(
        &options.reports,
        thresholds.static_analysis.max_errors,
    )?);
    entries.push(mutation(&options.reports, &thresholds, doc.tier, name)?);
    let mut scorecard = Scorecard::new(repo, Some(spec), &base, entries)?;
    scorecard.tier = doc.tier;
    Ok(scorecard)
}

fn red_proof(spec: &SpecDir, lock: Option<&Lock>) -> Entry {
    let rerun = |base: &str| format!("aperture dev spec lock {} --check --base {base}", spec.name);
    match lock {
        None => Entry::new(RED, Route::Test, rerun("<merge base>")).measured(
            Status::Skip,
            "no acceptance.lock yet",
            "every test RED at its lock's base",
        ),
        Some(lock) => Entry::new(RED, Route::Test, rerun(&lock.base))
            .measured(
                Status::Pass,
                format!(
                    "{} tests locked RED at {}",
                    lock.tests.len(),
                    short(&lock.base)
                ),
                "every test RED at its lock's base",
            )
            .with_evidence(vec![
                format!(
                    "{} records base {} and runner {}",
                    spec.lock(),
                    lock.base,
                    lock.runner
                ),
                "the red-proof job proved RED on the test pull request".to_owned(),
            ]),
    }
}

fn short(sha: &str) -> &str {
    sha.get(..12).unwrap_or(sha)
}

fn anti_cheat(repo: &Repo, base: &str) -> Result<Entry> {
    let hits = anticheat::run(repo, base)?;
    let status = if hits.is_empty() {
        Status::Pass
    } else {
        Status::Fail
    };
    Ok(Entry::new(
        ANTI_CHEAT,
        Route::Impl,
        format!("aperture dev verify branch --base {base}"),
    )
    .measured(status, format!("{} hits", hits.len()), "0 hits")
    .with_evidence(hits.iter().map(anticheat::Hit::evidence).collect()))
}

fn junit_cases(dir: &Path) -> Result<Option<Vec<reports::JunitCase>>> {
    let files = reports::find(dir, &["xml"]);
    if files.is_empty() {
        return Ok(None);
    }
    let mut cases = Vec::new();
    for file in files {
        cases.extend(reports::junit(&file)?);
    }
    Ok(Some(cases))
}

fn case_file(case: &reports::JunitCase) -> String {
    let file = case.classname.trim_start_matches("./");
    if file.starts_with(repo::ACCEPTANCE) {
        file.to_owned()
    } else {
        format!("{}/{file}", repo::ACCEPTANCE)
    }
}

fn result_text(result: &CaseResult) -> String {
    match result {
        CaseResult::Passed => "passed".to_owned(),
        CaseResult::Skipped => "skipped".to_owned(),
        CaseResult::Failed(message) => format!("failed: {}", crate::red::first_line(message)),
    }
}

fn acceptance_tests(
    repo: &Repo,
    spec: &SpecDir,
    doc: &SpecDoc,
    state: State,
    reports: &Path,
) -> Result<Entry> {
    let dir = reports.join("acceptance");
    let rerun = format!(
        "PLAYWRIGHT_JUNIT_OUTPUT_FILE=$PWD/reports/acceptance/{name}.xml pnpm --dir {acceptance} exec playwright test {name}/ --reporter=junit",
        acceptance = repo::ACCEPTANCE,
        name = spec.name
    );
    let entry = Entry::new(ACCEPTANCE_TESTS, Route::Impl, rerun);
    let threshold = "every scenario's test passes";
    if state == State::Approved {
        return Ok(entry.measured(
            Status::Skip,
            "state approved: no acceptance tests yet",
            threshold,
        ));
    }
    let Some(cases) = junit_cases(&dir)? else {
        return Ok(entry.measured(
            Status::Skip,
            format!("no JUnit XML under {}", relative(repo, &dir)),
            threshold,
        ));
    };
    let tests = acceptance::cases(repo, spec)?;
    let retired = retirements(repo, spec, &cases)?;
    let mut results = Vec::new();
    for scenario in &doc.scenarios {
        let Some(tag) = scenario.ac_tag() else {
            continue;
        };
        let key = format!("{} {tag}", spec.slug);
        if retired.iter().any(|item| item.scenario == key) {
            continue;
        }
        let file = tests
            .iter()
            .find(|test| test.tags.iter().any(|t| t == tag))
            .map(|test| test.file.clone());
        let run = cases.iter().find(|case| {
            file.as_deref() == Some(case_file(case).as_str()) && contains_exact(&case.name, tag)
        });
        results.push(ScenarioResult {
            scenario: key,
            file,
            result: run.map_or_else(
                || "missing from the report".to_owned(),
                |case| result_text(&case.result),
            ),
        });
    }
    let passed = results
        .iter()
        .filter(|result| result.result == "passed")
        .count();
    let status = if passed == results.len() {
        Status::Pass
    } else {
        Status::Fail
    };
    let mut evidence: Vec<String> = results
        .iter()
        .map(|result| {
            format!(
                "{}: {} ({})",
                result.scenario,
                result.result,
                result.file.as_deref().unwrap_or("no test file")
            )
        })
        .collect();
    evidence.extend(retired.iter().map(|item| {
        format!(
            "{}: retired by {}; replacement {} {}",
            item.scenario,
            item.retired_by,
            item.replacement.as_deref().unwrap_or("none"),
            if item.run {
                format!("run, {}", item.result)
            } else {
                "not run".to_owned()
            }
        )
    }));
    let mut entry = entry
        .measured(
            status,
            format!("{passed} of {} scenarios passed", results.len()),
            threshold,
        )
        .with_evidence(evidence);
    entry.scenarios = results;
    entry.retired = retired;
    Ok(entry)
}

fn retirements(
    repo: &Repo,
    spec: &SpecDir,
    cases: &[reports::JunitCase],
) -> Result<Vec<RetiredResult>> {
    let prefix = format!("{}/", spec.tests());
    let mut retired = Vec::new();
    for other in repo.specs()? {
        if other == *spec || repo.state(&other) != State::Delivered {
            continue;
        }
        let Some(lock) = Lock::load(repo, &other)? else {
            continue;
        };
        for item in lock
            .retires
            .iter()
            .filter(|item| item.file.starts_with(&prefix))
        {
            let run = item
                .replacement
                .as_ref()
                .and_then(|file| cases.iter().find(|case| case_file(case) == *file))
                .filter(|case| case.result != CaseResult::Skipped);
            retired.push(RetiredResult {
                scenario: item.scenario.clone(),
                retired_by: other.slug.clone(),
                replacement: item.replacement.clone(),
                run: run.is_some(),
                result: run.map_or_else(
                    || "not in the report".to_owned(),
                    |case| result_text(&case.result),
                ),
            });
        }
    }
    Ok(retired)
}

fn relative(repo: &Repo, path: &Path) -> String {
    acceptance::relative(&repo.root, path)
}

fn unit(reports: &Path) -> Result<Entry> {
    let entry = Entry::new(
        UNIT,
        Route::Impl,
        "bazel test //... && mkdir -p reports/unit && cp -rL bazel-testlogs/. reports/unit/"
            .to_owned(),
    );
    let threshold = "every unit and integration test passes";
    let Some(cases) = junit_cases(&reports.join("unit"))? else {
        return Ok(entry.measured(Status::Skip, "no JUnit XML under reports/unit", threshold));
    };
    let failed: Vec<String> = cases
        .iter()
        .filter_map(|case| match &case.result {
            CaseResult::Failed(message) => Some(format!(
                "{} {}: {}",
                case.classname,
                case.name,
                crate::red::first_line(message)
            )),
            _ => None,
        })
        .collect();
    let status = if failed.is_empty() {
        Status::Pass
    } else {
        Status::Fail
    };
    Ok(entry
        .measured(
            status,
            format!("{} of {} passed", cases.len() - failed.len(), cases.len()),
            threshold,
        )
        .with_evidence(failed))
}

fn static_analysis(reports: &Path, max_errors: u64) -> Result<Entry> {
    let entry = Entry::new(
        STATIC_ANALYSIS,
        Route::Impl,
        "aperture dev verify spec <spec> --json, after the linters write SARIF to reports/sarif/"
            .to_owned(),
    );
    let threshold = format!("at most {max_errors} errors");
    let files = reports::find(&reports.join("sarif"), &["sarif", "json"]);
    if files.is_empty() {
        return Ok(entry.measured(Status::Skip, "no SARIF under reports/sarif", threshold));
    }
    let mut results = Vec::new();
    for file in &files {
        results.extend(reports::sarif(file)?);
    }
    let errors: Vec<String> = results
        .iter()
        .filter(|result| result.level == "error")
        .map(|result| format!("{}: {}: {}", result.location, result.rule, result.message))
        .collect();
    let warnings = results
        .iter()
        .filter(|result| result.level == "warning")
        .count();
    let status = if errors.len() as u64 > max_errors {
        Status::Fail
    } else {
        Status::Pass
    };
    Ok(entry
        .measured(
            status,
            format!("{} errors, {warnings} warnings", errors.len()),
            threshold,
        )
        .with_evidence(errors))
}

fn mutation(
    reports: &Path,
    thresholds: &Thresholds,
    tier: Option<u8>,
    name: &str,
) -> Result<Entry> {
    let entry = Entry::new(
        MUTATION,
        Route::Impl,
        format!(
            "aperture dev verify spec {name} --json, after the mutation tool writes mutation-testing JSON for the changed lines to reports/mutation/"
        ),
    );
    let Some(limits) = tier.and_then(|tier| thresholds.tier(tier)) else {
        return Ok(entry.measured(
            Status::Skip,
            "no tier, so no mutation threshold",
            "quality/thresholds.yaml by tier",
        ));
    };
    let threshold = format!(
        "{}% from {} mutants; listed, not gated, below that",
        limits.mutation.score, limits.mutation.minimum_mutants
    );
    let files = reports::find(&reports.join("mutation"), &["json"]);
    if files.is_empty() {
        return Ok(entry.measured(
            Status::Skip,
            "no mutation-testing JSON under reports/mutation",
            threshold,
        ));
    }
    let scope = Globs::new(&thresholds.mutation_scope)?;
    let mut detected = 0usize;
    let mut survivors = Vec::new();
    for file in &files {
        let report = reports::mutation(file)?;
        for (path, mutants) in report.files.iter().filter(|(path, _)| scope.matches(path)) {
            for mutant in &mutants.mutants {
                match mutant.detected() {
                    Some(true) => detected += 1,
                    Some(false) => survivors.push(Survivor {
                        file: path.clone(),
                        line: mutant.location.start.line,
                        mutator: mutant.mutator.clone(),
                        status: mutant.status.clone(),
                    }),
                    None => {}
                }
            }
        }
    }
    let total = detected + survivors.len();
    if total == 0 {
        return Ok(entry.measured(Status::Skip, "no mutants in the mutation scope", threshold));
    }
    let score = detected as f64 * 100.0 / total as f64;
    let metric = format!("{detected} of {total} mutants detected ({score:.1}%)");
    let status = if total < limits.mutation.minimum_mutants || score >= limits.mutation.score {
        Status::Pass
    } else {
        Status::Fail
    };
    let mut evidence: Vec<String> = survivors
        .iter()
        .map(|survivor| {
            format!(
                "{}:{}: {} {}",
                survivor.file, survivor.line, survivor.mutator, survivor.status
            )
        })
        .collect();
    if total < limits.mutation.minimum_mutants {
        evidence.insert(
            0,
            format!(
                "{total} mutants is below the minimum of {}: listed for the verifier, not gated",
                limits.mutation.minimum_mutants
            ),
        );
    }
    let mut entry = entry
        .measured(status, metric, threshold)
        .with_evidence(evidence);
    entry.survivors = survivors;
    Ok(entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statuses_and_routes_serialise_as_the_scorecard_names_them() {
        let entry = Entry::new(MUTATION, Route::Impl, "x".into()).measured(Status::Fail, "1", "2");
        let json = serde_json::to_value(&entry).unwrap();
        assert_eq!(json["status"], "fail");
        assert_eq!(json["route"], "IMPL");
        for key in [
            "status",
            "metric",
            "threshold",
            "evidence",
            "rerun",
            "route",
        ] {
            assert!(json.get(key).is_some(), "{key}");
        }
        assert!(json.get("survivors").is_none());
    }

    #[test]
    fn a_junit_classname_maps_to_a_checkout_path() {
        let case = reports::JunitCase {
            classname: "001-good/ac-1.spec.ts".into(),
            name: "@AC-1 x".into(),
            result: CaseResult::Passed,
        };
        assert_eq!(case_file(&case), "tests/acceptance/001-good/ac-1.spec.ts");
    }

    #[test]
    fn ten_checks_make_a_scorecard() {
        let unique: std::collections::BTreeSet<_> = CHECKS.iter().collect();
        assert_eq!(unique.len(), 10);
    }
}
