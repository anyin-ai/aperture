use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::acceptance;
use crate::anticheat::{self, ANTI_CHEAT};
use crate::check::{self, Checker};
use crate::dependencies::{self, Level, Problem};
use crate::error::{Error, Result};
use crate::git;
use crate::lock::Lock;
use crate::markdown::contains_exact;
use crate::red::RED;
use crate::repo::{self, Repo, SpecDir, State};
use crate::reports::{self, CaseResult};
use crate::role::{self, SEPARATION};
use crate::rules::{Globs, Thresholds};
use crate::scenarios::outline_row_id;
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

const PASSED: &str = "passed";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScenarioResult {
    pub scenario: String,
    pub file: Option<String>,
    pub result: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<RowResult>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RowResult {
    pub row: usize,
    pub scenario: String,
    pub result: String,
}

pub fn scenario_result(
    key: &str,
    outline: bool,
    expected: usize,
    runs: &[&reports::JunitCase],
) -> (String, Vec<RowResult>) {
    if runs.is_empty() {
        return ("missing from the report".to_owned(), Vec::new());
    }
    if !outline {
        if runs.len() == 1 {
            return (result_text(&runs[0].result), Vec::new());
        }
        let rows: Vec<RowResult> = runs
            .iter()
            .enumerate()
            .map(|(index, case)| RowResult {
                row: index + 1,
                scenario: format!("{key} row {}", index + 1),
                result: result_text(&case.result),
            })
            .collect();
        let result = rows.iter().find(|row| row.result != PASSED).map_or_else(
            || PASSED.to_owned(),
            |row| format!("row {}: {}", row.row, row.result),
        );
        return (result, rows);
    }
    let expected = expected.max(1);
    let tag = key.rsplit_once(' ').map_or(key, |(_, tag)| tag);
    let mut by_row: BTreeMap<usize, &reports::JunitCase> = BTreeMap::new();
    let mut duplicates = Vec::new();
    let mut unknown = Vec::new();
    for case in runs {
        match outline_row_id(&case.name, tag) {
            Some(row) if row <= expected => {
                if by_row.insert(row, *case).is_some() && !duplicates.contains(&row) {
                    duplicates.push(row);
                }
            }
            Some(row) => unknown.push(format!("row {row}")),
            None => unknown.push(format!("{:?}", case.name)),
        }
    }
    let rows: Vec<RowResult> = by_row
        .iter()
        .map(|(&row, case)| RowResult {
            row,
            scenario: format!("{key} row {row}"),
            result: result_text(&case.result),
        })
        .collect();
    if !unknown.is_empty() {
        return (
            format!("unknown outline row(s): {}", unknown.join(", ")),
            rows,
        );
    }
    if !duplicates.is_empty() {
        let list: Vec<String> = duplicates.iter().map(|r| format!("row {r}")).collect();
        return (
            format!("duplicate outline row(s): {}", list.join(", ")),
            rows,
        );
    }
    let missing_rows: Vec<String> = (1..=expected)
        .filter(|row| !by_row.contains_key(row))
        .map(|row| format!("row {row}"))
        .collect();
    if !missing_rows.is_empty() {
        return (
            format!("missing outline row(s): {}", missing_rows.join(", ")),
            rows,
        );
    }
    let result = rows.iter().find(|row| row.result != PASSED).map_or_else(
        || PASSED.to_owned(),
        |row| format!("row {}: {}", row.row, row.result),
    );
    (result, rows)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RetiredResult {
    pub scenario: String,
    pub retired_by: String,
    pub replacement: Option<String>,
    pub run: bool,
    pub result: String,
}

impl RetiredResult {
    pub fn replaced(&self) -> bool {
        self.replacement.is_some() && self.run && self.result == PASSED
    }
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
    fn new(
        repo: &Repo,
        spec: Option<&SpecDir>,
        head: &str,
        base: &str,
        entries: Vec<Entry>,
    ) -> Result<Self> {
        let status = if entries.iter().any(|entry| entry.status == Status::Fail) {
            Status::Fail
        } else {
            Status::Pass
        };
        Ok(Self {
            spec: spec.map(|spec| spec.name.clone()),
            state: spec.map(|spec| repo.state(spec).to_string()),
            tier: None,
            commit: head.to_owned(),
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

    pub fn staleness(&self, repo: &Repo, spec: &SpecDir, base: &str) -> Result<Option<String>> {
        let head = git::resolve(&repo.root, "HEAD")?;
        let mut stale = Vec::new();
        if self.spec.as_deref() != Some(spec.name.as_str()) {
            stale.push(format!(
                "spec {}, not {}",
                self.spec.as_deref().unwrap_or("none"),
                spec.name
            ));
        }
        if self.commit != head {
            stale.push(format!("commit {}, not HEAD {head}", self.commit));
        }
        if self.base != base {
            stale.push(format!("base {}, not {base}", self.base));
        }
        let dirty = dirty_checked_paths(repo)?;
        if !dirty.is_empty() {
            stale.push(format!("dirty checkout ({})", dirty.join(", ")));
        }
        Ok((!stale.is_empty()).then(|| {
            format!(
                "{} is for {}; rebuilding it",
                Self::path(spec),
                stale.join(", ")
            )
        }))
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

fn dirty_checked_paths(repo: &Repo) -> Result<Vec<String>> {
    git::dirty_paths(&repo.root)
}

fn ensure_clean_checkout(repo: &Repo) -> Result<()> {
    let dirty = dirty_checked_paths(repo)?;
    if !dirty.is_empty() {
        return Err(Error::new(format!(
            "checkout has uncommitted changes ({}); commit or clean them before running SHA-keyed verification",
            dirty.join(", ")
        )));
    }
    Ok(())
}

fn pinned_trusted_base(root: &Path, head: &str, base: Option<&str>) -> Result<Option<String>> {
    let reference = match base {
        Some(reference) => reference,
        None => match git::trusted_default_base(root) {
            Some(reference) => reference,
            None => return Ok(None),
        },
    };
    Ok(Some(
        git::run(root, &["merge-base", head, reference])?
            .trim()
            .to_owned(),
    ))
}

fn pinned_merge_base(root: &Path, head: &str, base: Option<&str>) -> Result<String> {
    let reference = base.map_or_else(|| git::default_base(root), str::to_owned);
    Ok(git::run(root, &["merge-base", head, &reference])?
        .trim()
        .to_owned())
}

fn verify_head_stable(root: &Path, head: &str) -> Result<()> {
    let current = git::resolve(root, "HEAD")?;
    if current != head {
        return Err(Error::new(format!(
            "checkout HEAD moved during verification ({head} -> {current}); re-run verification on a stable checkout"
        )));
    }
    Ok(())
}

fn verify_checkout_stable(repo: &Repo, head: &str) -> Result<()> {
    ensure_clean_checkout(repo)?;
    verify_head_stable(&repo.root, head)
}

#[cfg(unix)]
fn link_snapshot_node_modules(
    source_root: &Path,
    snapshot_root: &Path,
    relative: &Path,
) -> Result<()> {
    let source = source_root.join(relative);
    if !source.exists() {
        return Ok(());
    }
    let target = snapshot_root.join(relative);
    if !matches!(
        target.symlink_metadata(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound
    ) {
        return Ok(());
    }
    let Some(parent) = target.parent() else {
        return Ok(());
    };
    let canonical_snapshot =
        std::fs::canonicalize(snapshot_root).map_err(|error| Error::io(snapshot_root, &error))?;
    let Ok(canonical_parent) = std::fs::canonicalize(parent) else {
        return Ok(());
    };
    if !canonical_parent.is_dir() || !canonical_parent.starts_with(&canonical_snapshot) {
        return Ok(());
    }
    let canonical_source =
        std::fs::canonicalize(&source).map_err(|error| Error::io(&source, &error))?;
    std::os::unix::fs::symlink(&canonical_source, &target)
        .map_err(|error| Error::io(&target, &error))?;
    Ok(())
}

fn snapshot_repo(repo: &Repo, head: &str) -> Result<(git::DetachedWorktree, Repo)> {
    let snapshot = git::DetachedWorktree::at(&repo.root, head)?;
    let root = snapshot.path().to_path_buf();
    #[cfg(unix)]
    {
        link_snapshot_node_modules(&repo.root, &root, Path::new("node_modules"))?;
        link_snapshot_node_modules(
            &repo.root,
            &root,
            &Path::new(repo::ACCEPTANCE).join("node_modules"),
        )?;
    }
    let tooling = if repo.tooling == repo.root {
        None
    } else {
        Some(repo.tooling.clone())
    };
    Ok((snapshot, Repo::new(root, tooling)))
}

pub fn branch(repo: &Repo, options: &Options) -> Result<Scorecard> {
    let head = git::resolve(&repo.root, "HEAD")?;
    ensure_clean_checkout(repo)?;
    let base = pinned_merge_base(&repo.root, &head, options.base.as_deref())?;
    let (_snapshot, pinned) = snapshot_repo(repo, &head)?;
    let entries = vec![anti_cheat(&pinned, &base)?];
    let scorecard = Scorecard::new(&pinned, None, &head, &base, entries)?;
    verify_checkout_stable(repo, &head)?;
    Ok(scorecard)
}

pub fn spec(repo: &Repo, spec: &SpecDir, options: &Options) -> Result<Scorecard> {
    let head = git::resolve(&repo.root, "HEAD")?;
    ensure_clean_checkout(repo)?;
    let trusted_base = pinned_trusted_base(&repo.root, &head, options.base.as_deref())?;
    let base = match &trusted_base {
        Some(sha) => sha.clone(),
        None => pinned_merge_base(&repo.root, &head, options.base.as_deref())?,
    };
    let (_snapshot, pinned) = snapshot_repo(repo, &head)?;
    let doc = SpecDoc::load(&pinned, spec)?;
    let state = pinned.state(spec);
    let thresholds = Thresholds::load(&pinned.tooling)?;
    let report = Checker::new(&pinned)?.check(spec)?;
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
    let quoted_name = shell_quote(name);
    let mut entries = vec![
        counted(
            SPEC_CHECK,
            Route::Spec,
            format!(
                "aperture dev spec check {quoted_name} --only {} --only {}",
                check::STRUCTURE,
                check::GLOSSARY
            ),
            findings(&[check::STRUCTURE, check::GLOSSARY]),
        ),
        counted(
            check::TRACE,
            Route::Test,
            format!(
                "aperture dev spec check {quoted_name} --only {}",
                check::TRACE
            ),
            findings(&[check::TRACE]),
        ),
        counted(
            check::INTEGRITY,
            Route::Test,
            format!(
                "aperture dev spec check {quoted_name} --only {}",
                check::INTEGRITY
            ),
            findings(&[check::INTEGRITY]),
        ),
    ];
    if state == State::Approved {
        for entry in &mut entries[1..] {
            entry.metric = format!("state approved; {}", entry.metric);
        }
    }
    let integrity_clean = findings(&[check::INTEGRITY]).is_empty();
    entries.push(red_proof(
        &pinned,
        spec,
        trusted_base.as_deref(),
        &base,
        state,
        integrity_clean,
    )?);
    let roles = role::check(&pinned, Some(&base))?;
    entries.push(counted(
        SEPARATION,
        Route::Impl,
        format!("aperture dev role check --base {}", shell_quote(&base)),
        roles.findings.iter().map(ToString::to_string).collect(),
    ));
    entries.push(anti_cheat(&pinned, &base)?);
    entries.push(acceptance_tests(
        &pinned,
        spec,
        &doc,
        state,
        &base,
        &options.reports,
    )?);
    entries.push(unit(&options.reports, state)?);
    entries.push(static_analysis(
        &options.reports,
        thresholds.static_analysis.max_errors,
        state,
        &dependencies::check(&pinned)?,
    )?);
    entries.push(mutation(
        &options.reports,
        &thresholds,
        doc.tier,
        name,
        state,
        &changed_lines_at(&pinned, &base, &head)?,
    )?);
    let mut scorecard = Scorecard::new(&pinned, Some(spec), &head, &base, entries)?;
    scorecard.tier = doc.tier;
    verify_checkout_stable(repo, &head)?;
    Ok(scorecard)
}

fn red_proof(
    repo: &Repo,
    spec: &SpecDir,
    trusted_base: Option<&str>,
    fallback_base: &str,
    state: State,
    integrity_clean: bool,
) -> Result<Entry> {
    let rerun = |target: &str| {
        format!(
            "aperture dev spec lock {} --check --base {}",
            shell_quote(&spec.name),
            shell_quote(target)
        )
    };
    let rerun_base = trusted_base.unwrap_or(fallback_base);
    let bootstrap = role::BOOTSTRAP_SPECS.contains(&spec.name.as_str());
    if bootstrap {
        let has_tests = !acceptance::files(repo, spec)?.is_empty();
        let lock = Lock::load(repo, spec).ok().flatten();
        return Ok(match lock {
            None if check::requires_lock(spec, state, has_tests, repo.is_isolated()) => {
                Entry::new(RED, Route::Test, rerun(rerun_base))
                    .measured(
                        Status::Fail,
                        "missing acceptance.lock",
                        "every test RED at its lock's base",
                    )
                    .with_evidence(vec![format!(
                        "{} is missing for spec {}",
                        spec.lock(),
                        spec.name
                    )])
            }
            None => Entry::new(RED, Route::Test, rerun(rerun_base))
                .measured(
                    Status::Skip,
                    "bootstrap RED gate waived (ADR 0009); no acceptance.lock",
                    "every test RED at its lock's base",
                )
                .with_evidence(vec![
                    "bootstrap spec RED gate is waived by ADR 0009; not verified by CI red-proof"
                        .to_owned(),
                ]),
            Some(lock) => Entry::new(RED, Route::Test, rerun(&lock.base))
                .measured(
                    Status::Skip,
                    format!(
                        "bootstrap RED gate waived (ADR 0009); {} tests locked at {}",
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
                    "bootstrap spec RED gate is waived by ADR 0009; not verified by CI red-proof"
                        .to_owned(),
                ]),
        });
    }
    Ok(
        match crate::red::assess_reuse(repo, spec, trusted_base, Some(integrity_clean))? {
            crate::red::ReuseDecision::NotNeeded => Entry::new(RED, Route::Test, rerun(rerun_base))
                .measured(
                    Status::Skip,
                    "no acceptance.lock yet",
                    "every test RED at its lock's base",
                ),
            crate::red::ReuseDecision::MissingRequired { reasons } => {
                Entry::new(RED, Route::Test, rerun(rerun_base))
                    .measured(
                        Status::Fail,
                        "missing acceptance.lock",
                        "every test RED at its lock's base",
                    )
                    .with_evidence(reasons)
            }
            crate::red::ReuseDecision::Reusable {
                base: lock_base,
                runner,
                tests,
            } => Entry::new(RED, Route::Test, rerun(&lock_base))
                .measured(
                    Status::Pass,
                    format!(
                        "{tests} tests locked RED at {} (reused: trusted ancestry and unchanged inputs)",
                        short(&lock_base)
                    ),
                    "every test RED at its lock's base",
                )
                .with_evidence(vec![
                    format!(
                        "{} records ancestor base {} and runner {}",
                        spec.lock(),
                        lock_base,
                        runner
                    ),
                    "trusted ancestry verified and no relevant RED inputs changed since base"
                        .to_owned(),
                ]),
            crate::red::ReuseDecision::NeedsFresh { reasons } => match trusted_base {
                Some(base) => match crate::red::lock(repo, spec, Some(base), true) {
                    Ok(result) if result.findings.is_empty() && result.lock.is_some() => {
                        let lock = result.lock.unwrap();
                        let mut evidence = Vec::new();
                        if let Some(product) = result.product {
                            evidence.push(product);
                        }
                        evidence.push(format!(
                            "{} matched fresh RED proof at {} and runner {}",
                            spec.lock(),
                            lock.base,
                            lock.runner
                        ));
                        Entry::new(RED, Route::Test, rerun(base))
                            .measured(
                                Status::Pass,
                                format!(
                                    "{} tests proven RED at {} (fresh proof)",
                                    lock.tests.len(),
                                    short(&lock.base)
                                ),
                                "every test RED at its lock's base",
                            )
                            .with_evidence(evidence)
                    }
                    Ok(result) => {
                        let mut evidence = reasons;
                        evidence.extend(result.findings.iter().map(ToString::to_string));
                        Entry::new(RED, Route::Test, rerun(base))
                            .measured(
                                Status::Fail,
                                format!(
                                    "fresh RED proof failed ({} findings)",
                                    result.findings.len()
                                ),
                                "every test RED at its lock's base",
                            )
                            .with_evidence(evidence)
                    }
                    Err(error) => {
                        let mut evidence = reasons;
                        evidence.push(format!("fresh RED proof failed: {error}"));
                        Entry::new(RED, Route::Test, rerun(base))
                            .measured(
                                Status::Fail,
                                format!(
                                    "fresh RED proof required ({} reuse blockers)",
                                    evidence.len().saturating_sub(1)
                                ),
                                "every test RED at its lock's base",
                            )
                            .with_evidence(evidence)
                    }
                },
                None => Entry::new(RED, Route::Test, rerun(rerun_base))
                    .measured(
                        Status::Fail,
                        format!(
                            "fresh RED proof required ({} reuse blockers)",
                            reasons.len()
                        ),
                        "every test RED at its lock's base",
                    )
                    .with_evidence(reasons),
            },
            crate::red::ReuseDecision::Unverifiable { reasons } => {
                Entry::new(RED, Route::Test, rerun(rerun_base))
                    .measured(
                        Status::Fail,
                        format!(
                            "cannot verify RED reuse ({} inspection errors)",
                            reasons.len()
                        ),
                        "every test RED at its lock's base",
                    )
                    .with_evidence(reasons)
            }
        },
    )
}

fn missing(state: State) -> Status {
    if state == State::Approved {
        Status::Skip
    } else {
        Status::Fail
    }
}

fn missing_metric(state: State, what: &str) -> String {
    if state == State::Approved {
        format!("{what}; not needed while the spec is approved")
    } else {
        format!("{what}; a {state} spec is not verified without it")
    }
}

pub type ChangedLines = Option<BTreeMap<String, BTreeSet<usize>>>;

pub fn changed_lines(repo: &Repo, base: &str) -> Result<ChangedLines> {
    let head = git::resolve(&repo.root, "HEAD")?;
    changed_lines_at(repo, base, &head)
}

fn changed_lines_at(repo: &Repo, base: &str, head: &str) -> Result<ChangedLines> {
    if head == git::resolve(&repo.root, base)? {
        return Ok(None);
    }
    let mut changed: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
    for line in git::diff_lines_between(&repo.root, base, head)?
        .into_iter()
        .filter(|line| line.added)
    {
        changed.entry(line.path).or_default().insert(line.line);
    }
    Ok(Some(changed))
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
        format!("aperture dev verify branch --base {}", shell_quote(base)),
    )
    .measured(status, format!("{} hits", hits.len()), "0 hits")
    .with_evidence(hits.iter().map(anticheat::Hit::evidence).collect()))
}

fn junit_cases(dir: &Path) -> Result<Option<Vec<reports::JunitCase>>> {
    let files = reports::find(dir, &["xml"])?;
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
        CaseResult::Passed => PASSED.to_owned(),
        CaseResult::Skipped => "skipped".to_owned(),
        CaseResult::Failed(message) => format!("failed: {}", crate::red::first_line(message)),
    }
}

struct ActiveReplacement<'a> {
    spec: &'a SpecDir,
    doc: &'a SpecDoc,
    tag: String,
    file: String,
}

enum DirectRetirement<'a> {
    None,
    Active(ActiveReplacement<'a>),
    Invalid(String),
}

enum TerminalReplacement<'a> {
    Active(ActiveReplacement<'a>),
    Circular,
    Invalid(String),
}

type RetirementMatch<'a> = (&'a SpecDoc, Option<(&'a Lock, &'a crate::lock::Retired)>);

fn direct_replacement<'a>(
    target_spec: &SpecDir,
    target_tag: &str,
    others: &'a [(SpecDoc, Option<Lock>)],
) -> DirectRetirement<'a> {
    let prefix = format!("{}/", target_spec.tests());
    let mut matches: Vec<RetirementMatch<'a>> = Vec::new();
    for (other_doc, lock) in others {
        let mut matched_in_lock = false;
        if let Some(lock) = lock {
            for item in lock
                .retires
                .iter()
                .filter(|item| item.file.starts_with(&prefix))
            {
                let Some(item_tag) = item.scenario.rsplit_once(' ').map(|(_, tag)| tag) else {
                    continue;
                };
                if item_tag == target_tag {
                    matched_in_lock = true;
                    matches.push((other_doc, Some((lock, item))));
                }
            }
        }
        if !matched_in_lock
            && other_doc
                .supersedes
                .iter()
                .any(|entry| target_spec.matches(&entry.spec) && entry.tag == target_tag)
        {
            matches.push((other_doc, None));
        }
    }
    match matches.as_slice() {
        [] => DirectRetirement::None,
        [(other_doc, Some((lock, item)))] => {
            let declared_tag = other_doc
                .supersedes
                .iter()
                .find(|entry| target_spec.matches(&entry.spec) && entry.tag == target_tag)
                .and_then(|entry| entry.replaced_by.as_deref());
            match (item.replacement.as_deref(), declared_tag) {
                (Some(file), Some(tag)) => {
                    if lock
                        .tests
                        .iter()
                        .any(|test| test.file == file && test.scenario == tag)
                        && other_doc.scenario(tag).is_some()
                    {
                        DirectRetirement::Active(ActiveReplacement {
                            spec: &other_doc.dir,
                            doc: other_doc,
                            tag: tag.to_owned(),
                            file: file.to_owned(),
                        })
                    } else {
                        DirectRetirement::Invalid(format!(
                            "replacement declaration mismatch for {} ({file} {tag})",
                            other_doc.dir.name
                        ))
                    }
                }
                _ => DirectRetirement::Invalid(format!(
                    "missing declared replacement scenario or file in {}",
                    other_doc.dir.name
                )),
            }
        }
        [(other_doc, None)] => DirectRetirement::Invalid(format!(
            "{} supersedes {} {target_tag} without a matching retirement record in {}",
            other_doc.dir.name,
            target_spec.slug,
            other_doc.dir.lock()
        )),
        many => {
            let specs: Vec<&str> = many
                .iter()
                .map(|(other_doc, _)| other_doc.dir.name.as_str())
                .collect();
            DirectRetirement::Invalid(format!(
                "ambiguous retirement of {} {target_tag}: claimed by {}",
                target_spec.slug,
                specs.join(", ")
            ))
        }
    }
}

fn terminal_replacement<'a>(
    first: ActiveReplacement<'a>,
    others: &'a [(SpecDoc, Option<Lock>)],
) -> TerminalReplacement<'a> {
    let mut visited = BTreeSet::new();
    let mut current = first;
    while visited.insert((current.spec.name.clone(), current.tag.clone())) {
        match direct_replacement(current.spec, &current.tag, others) {
            DirectRetirement::Active(next) => current = next,
            DirectRetirement::None => return TerminalReplacement::Active(current),
            DirectRetirement::Invalid(reason) => return TerminalReplacement::Invalid(reason),
        }
    }
    TerminalReplacement::Circular
}

fn retired_tags_for(spec: &SpecDir, others: &[(SpecDoc, Option<Lock>)]) -> BTreeSet<String> {
    let prefix = format!("{}/", spec.tests());
    let mut tags = BTreeSet::new();
    for (other_doc, lock) in others {
        if let Some(lock) = lock {
            for item in lock
                .retires
                .iter()
                .filter(|item| item.file.starts_with(&prefix))
            {
                if let Some((_, tag)) = item.scenario.rsplit_once(' ') {
                    tags.insert(tag.to_owned());
                }
            }
        }
        for entry in &other_doc.supersedes {
            if spec.matches(&entry.spec) {
                tags.insert(entry.tag.clone());
            }
        }
    }
    tags
}

fn replacement_targets_from(spec: &SpecDir, others: &[(SpecDoc, Option<Lock>)]) -> Vec<String> {
    let acceptance_prefix = format!("{}/", repo::ACCEPTANCE);
    let mut targets = BTreeSet::new();
    for target_tag in retired_tags_for(spec, others) {
        if let DirectRetirement::Active(first) = direct_replacement(spec, &target_tag, others)
            && let TerminalReplacement::Active(terminal) = terminal_replacement(first, others)
        {
            let rel = terminal
                .file
                .strip_prefix(&acceptance_prefix)
                .unwrap_or(&terminal.file);
            targets.insert(rel.to_owned());
        }
    }
    targets.into_iter().collect()
}

fn validate_delivered_lock(repo: &Repo, other_doc: &SpecDoc, lock: Lock) -> Result<Option<Lock>> {
    for retired in &lock.retires {
        let Some((target_ref, tag)) = retired.scenario.rsplit_once(' ') else {
            return Ok(None);
        };
        let Ok(target) = repo.resolve(target_ref) else {
            return Ok(None);
        };
        if !check::Checker::retired_matches_target(repo, retired, &target, tag)? {
            return Ok(None);
        }
        if let Some(rep_file) = retired.replacement.as_deref() {
            if rep_file.split('/').any(|part| part == "..") {
                return Ok(None);
            }
            let Some(rep_tag) = other_doc
                .supersedes
                .iter()
                .find(|entry| target.matches(&entry.spec) && entry.tag == tag)
                .and_then(|entry| entry.replaced_by.as_deref())
            else {
                return Ok(None);
            };
            let Some(locked_test) = lock
                .tests
                .iter()
                .find(|test| test.file == rep_file && test.scenario == rep_tag)
            else {
                return Ok(None);
            };
            let rep_path = repo.path(rep_file);
            if !rep_path.is_file() || crate::lock::sha256(&rep_path)? != locked_test.sha256 {
                return Ok(None);
            }
        }
    }
    Ok(Some(lock))
}

fn delivered_others(repo: &Repo, spec: &SpecDir) -> Result<Vec<(SpecDoc, Option<Lock>)>> {
    let mut others = Vec::new();
    for other in repo.specs()? {
        if other == *spec || repo.state(&other) != State::Delivered {
            continue;
        }
        let other_doc = SpecDoc::load(repo, &other)?;
        let lock = match Lock::load(repo, &other)? {
            Some(lock) => validate_delivered_lock(repo, &other_doc, lock)?,
            None => None,
        };
        others.push((other_doc, lock));
    }
    Ok(others)
}

fn active_replacement_targets(repo: &Repo, spec: &SpecDir) -> Result<Vec<String>> {
    let others = delivered_others(repo, spec)?;
    Ok(replacement_targets_from(spec, &others))
}

fn shell_quote(arg: &str) -> String {
    format!("'{}'", arg.replace('\'', "'\\''"))
}

fn escape_playwright_regex(target: &str) -> String {
    let mut escaped = String::with_capacity(target.len());
    for ch in target.chars() {
        if matches!(
            ch,
            '\\' | '^' | '$' | '.' | '*' | '+' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '|'
        ) {
            escaped.push('\\');
        }
        escaped.push(ch);
    }
    escaped
}

fn format_acceptance_rerun(
    spec: &SpecDir,
    replacements: &[String],
    base: &str,
    reports: &Path,
) -> String {
    let mut args = vec![shell_quote(&escape_playwright_regex(&format!(
        "{}/",
        spec.name
    )))];
    args.extend(
        replacements
            .iter()
            .map(|target| shell_quote(&escape_playwright_regex(target))),
    );
    let spec_arg = shell_quote(&spec.name);
    let base_arg = shell_quote(base);
    let reports_arg = shell_quote(&reports.to_string_lossy());
    format!(
        "reports={reports_arg} && case \"$reports\" in /*) ;; *) reports=\"$PWD/$reports\" ;; esac && tmp=${{TMPDIR:-/tmp}} && run=$(mktemp -d \"${{tmp%/}}/aperture-rerun.XXXXXX\") && mkdir -p \"$run/acceptance\" && for d in unit sarif mutation; do if [ -d \"$reports/$d\" ]; then ln -s \"$reports/$d\" \"$run/$d\"; fi; done && (PLAYWRIGHT_JUNIT_OUTPUT_FILE=\"$run/acceptance/junit.xml\" pnpm --dir {acceptance} exec playwright test {targets} --reporter=junit; rc=$?; if [ -s \"$run/acceptance/junit.xml\" ]; then aperture dev verify spec {spec_arg} --base {base_arg} --json --reports \"$run\"; vrc=$?; if [ \"$rc\" -ne 0 ]; then exit \"$rc\"; fi; exit \"$vrc\"; else if [ \"$rc\" -ne 0 ]; then exit \"$rc\"; fi; exit 1; fi)",
        acceptance = repo::ACCEPTANCE,
        targets = args.join(" ")
    )
}

fn acceptance_rerun(repo: &Repo, spec: &SpecDir, base: &str, reports: &Path) -> Result<String> {
    let replacements = active_replacement_targets(repo, spec)?;
    Ok(format_acceptance_rerun(spec, &replacements, base, reports))
}

fn acceptance_tests(
    repo: &Repo,
    spec: &SpecDir,
    doc: &SpecDoc,
    state: State,
    base: &str,
    reports: &Path,
) -> Result<Entry> {
    let dir = reports.join("acceptance");
    let rerun = acceptance_rerun(repo, spec, base, reports)?;
    let entry = Entry::new(ACCEPTANCE_TESTS, Route::Impl, rerun);
    let threshold = "every scenario's test passes";
    let cases = match junit_cases(&dir) {
        Ok(cases) => cases,
        Err(error) => {
            return Ok(entry
                .measured(Status::Fail, "unreadable acceptance JUnit XML", threshold)
                .with_evidence(vec![error.to_string()]));
        }
    };
    if state == State::Approved {
        return Ok(entry.measured(
            Status::Skip,
            "state approved: no acceptance tests yet",
            threshold,
        ));
    }
    let Some(cases) = cases else {
        return Ok(entry.measured(
            missing(state),
            missing_metric(
                state,
                &format!("no JUnit XML under {}", relative(repo, &dir)),
            ),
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
        let runs: Vec<&reports::JunitCase> = cases
            .iter()
            .filter(|case| {
                file.as_deref() == Some(case_file(case).as_str()) && contains_exact(&case.name, tag)
            })
            .collect();
        let expected = if scenario.outline {
            scenario.examples.max(1)
        } else {
            1
        };
        let (result, rows) = scenario_result(&key, scenario.outline, expected, &runs);
        results.push(ScenarioResult {
            scenario: key,
            file,
            result,
            rows,
        });
    }
    let passed = results
        .iter()
        .filter(|result| result.result == PASSED)
        .count();
    let replaced = retired.iter().filter(|item| item.replaced()).count();
    let status = if passed == results.len() && replaced == retired.len() {
        Status::Pass
    } else {
        Status::Fail
    };
    let mut evidence = Vec::new();
    for result in &results {
        evidence.push(format!(
            "{}: {} ({})",
            result.scenario,
            result.result,
            result.file.as_deref().unwrap_or("no test file")
        ));
        evidence.extend(
            result
                .rows
                .iter()
                .map(|row| format!("{}: {}", row.scenario, row.result)),
        );
    }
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
    let mut metric = format!("{passed} of {} scenarios passed", results.len());
    if !retired.is_empty() {
        metric.push_str(&format!(
            "; {replaced} of {} retired scenarios replaced by a passing test",
            retired.len()
        ));
    }
    let mut entry = entry
        .measured(status, metric, threshold)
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
    let others = delivered_others(repo, spec)?;
    Ok(retirements_from(spec, &others, cases))
}

fn retirements_from(
    spec: &SpecDir,
    others: &[(SpecDoc, Option<Lock>)],
    cases: &[reports::JunitCase],
) -> Vec<RetiredResult> {
    let prefix = format!("{}/", spec.tests());
    let mut retired = Vec::new();
    for (other_doc, lock) in others {
        let Some(lock) = lock else {
            continue;
        };
        for item in lock
            .retires
            .iter()
            .filter(|item| item.file.starts_with(&prefix) && !item.scenario.contains(' '))
        {
            retired.push(RetiredResult {
                scenario: item.scenario.clone(),
                retired_by: other_doc.dir.slug.clone(),
                replacement: item.replacement.clone(),
                run: false,
                result: "missing declared replacement scenario or file".to_owned(),
            });
        }
    }
    for target_tag in retired_tags_for(spec, others) {
        let scenario_key = format!("{} {target_tag}", spec.slug);
        match direct_replacement(spec, &target_tag, others) {
            DirectRetirement::None => {}
            DirectRetirement::Invalid(reason) => {
                let mut claimers = Vec::new();
                let mut single_replacement = None;
                for (other_doc, lock) in others {
                    let mut claimed = false;
                    if let Some(lock) = lock {
                        for item in lock
                            .retires
                            .iter()
                            .filter(|item| item.file.starts_with(&prefix))
                        {
                            if item.scenario.rsplit_once(' ').map(|(_, tag)| tag)
                                == Some(target_tag.as_str())
                            {
                                claimed = true;
                                single_replacement = item.replacement.clone();
                            }
                        }
                    }
                    if !claimed
                        && other_doc
                            .supersedes
                            .iter()
                            .any(|entry| spec.matches(&entry.spec) && entry.tag == target_tag)
                    {
                        claimed = true;
                    }
                    if claimed {
                        claimers.push(other_doc.dir.slug.as_str());
                    }
                }
                let replacement = if claimers.len() == 1 {
                    single_replacement
                } else {
                    None
                };
                retired.push(RetiredResult {
                    scenario: scenario_key,
                    retired_by: claimers.join(", "),
                    replacement,
                    run: false,
                    result: reason,
                });
            }
            DirectRetirement::Active(first) => {
                let retired_by = first.spec.slug.clone();
                let first_spec_name = first.spec.name.clone();
                let first_file = first.file.clone();
                let first_tag = first.tag.clone();
                let (replacement, run, result) = match terminal_replacement(first, others) {
                    TerminalReplacement::Circular => (
                        Some(first_file.clone()),
                        false,
                        format!(
                            "circular retirement chain starting at {first_spec_name} ({first_file} {first_tag})"
                        ),
                    ),
                    TerminalReplacement::Invalid(reason) => (
                        Some(first_file.clone()),
                        false,
                        format!(
                            "invalid retirement chain starting at {first_spec_name} ({first_file} {first_tag}): {reason}"
                        ),
                    ),
                    TerminalReplacement::Active(terminal) => {
                        let scenario = terminal
                            .doc
                            .scenario(&terminal.tag)
                            .expect("terminal replacement scenario validated");
                        let runs: Vec<&reports::JunitCase> = cases
                            .iter()
                            .filter(|case| {
                                case_file(case) == terminal.file
                                    && contains_exact(&case.name, &terminal.tag)
                            })
                            .collect();
                        let expected = if scenario.outline {
                            scenario.examples.max(1)
                        } else {
                            1
                        };
                        let key = format!("{} {}", terminal.spec.slug, terminal.tag);
                        let (outcome, _) = scenario_result(&key, scenario.outline, expected, &runs);
                        let executed = runs.iter().any(|case| case.result != CaseResult::Skipped);
                        (Some(terminal.file), executed, outcome)
                    }
                };
                retired.push(RetiredResult {
                    scenario: scenario_key,
                    retired_by,
                    replacement,
                    run,
                    result,
                });
            }
        }
    }
    retired
}

fn relative(repo: &Repo, path: &Path) -> String {
    acceptance::relative(&repo.root, path)
}

fn unit(reports: &Path, state: State) -> Result<Entry> {
    let entry = Entry::new(
        UNIT,
        Route::Impl,
        "bazel test //... && mkdir -p reports/unit && cp -rL bazel-testlogs/. reports/unit/"
            .to_owned(),
    );
    let threshold = "every unit and integration test passes";
    let cases = match junit_cases(&reports.join("unit")) {
        Ok(Some(cases)) => cases,
        Ok(None) => {
            return Ok(entry.measured(
                missing(state),
                missing_metric(state, "no JUnit XML under reports/unit"),
                threshold,
            ));
        }
        Err(error) => {
            return Ok(entry
                .measured(Status::Fail, "unreadable unit JUnit XML", threshold)
                .with_evidence(vec![error.to_string()]));
        }
    };
    let mut passed = 0usize;
    let mut skipped = 0usize;
    let mut failed = Vec::new();
    for case in &cases {
        match &case.result {
            CaseResult::Passed => passed += 1,
            CaseResult::Skipped => skipped += 1,
            CaseResult::Failed(message) => failed.push(format!(
                "{} {}: {}",
                case.classname,
                case.name,
                crate::red::first_line(message)
            )),
        }
    }
    let executed = passed + failed.len();
    if executed == 0 {
        return Ok(entry.measured(
            missing(state),
            missing_metric(
                state,
                &format!("no unit tests executed ({skipped} skipped)"),
            ),
            threshold,
        ));
    }
    let status = if failed.is_empty() {
        Status::Pass
    } else {
        Status::Fail
    };
    let metric = if skipped == 0 {
        format!("{passed} of {executed} passed")
    } else {
        format!("{passed} of {executed} executed passed ({skipped} skipped)")
    };
    Ok(entry
        .measured(status, metric, threshold)
        .with_evidence(failed))
}

fn static_analysis(
    reports: &Path,
    max_errors: u64,
    state: State,
    dependencies: &[Problem],
) -> Result<Entry> {
    let entry = Entry::new(
        STATIC_ANALYSIS,
        Route::Impl,
        "aperture dev verify dependencies, then aperture dev verify spec <spec> --json after the linters write SARIF to reports/sarif/"
            .to_owned(),
    );
    let threshold = format!("at most {max_errors} errors, counting the dependency policy");
    let mut errors: Vec<String> = dependencies
        .iter()
        .filter(|problem| problem.level == Level::Error)
        .map(Problem::evidence)
        .collect();
    let mut warnings = dependencies.len() - errors.len();
    let files = match reports::find(&reports.join("sarif"), &["sarif", "json"]) {
        Ok(files) => files,
        Err(error) => {
            errors.push(error.to_string());
            return Ok(entry
                .measured(Status::Fail, "unreadable SARIF report", threshold)
                .with_evidence(errors));
        }
    };
    if files.is_empty() {
        let status = if errors.len() as u64 > max_errors {
            Status::Fail
        } else {
            missing(state)
        };
        return Ok(entry
            .measured(
                status,
                missing_metric(
                    state,
                    &format!(
                        "no SARIF under reports/sarif; {} dependency policy errors",
                        errors.len()
                    ),
                ),
                threshold,
            )
            .with_evidence(errors));
    }
    for file in &files {
        let results = match reports::sarif(file) {
            Ok(results) => results,
            Err(error) => {
                errors.push(error.to_string());
                return Ok(entry
                    .measured(Status::Fail, "unreadable SARIF report", threshold)
                    .with_evidence(errors));
            }
        };
        for result in results {
            match result.level.as_str() {
                "error" => errors.push(format!(
                    "{}: {}: {}",
                    result.location, result.rule, result.message
                )),
                "warning" => warnings += 1,
                _ => {}
            }
        }
    }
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
    state: State,
    changed: &ChangedLines,
) -> Result<Entry> {
    let entry = Entry::new(
        MUTATION,
        Route::Impl,
        format!(
            "aperture dev verify spec {} --json, after the mutation tool writes mutation-testing JSON for the changed lines to reports/mutation/",
            shell_quote(name)
        ),
    );
    let limits = tier.and_then(|tier| thresholds.tier(tier));
    let threshold = limits.map_or_else(
        || "quality/thresholds.yaml by tier".to_owned(),
        |limits| {
            format!(
                "{}% of the mutants on changed lines from {} mutants; listed, not gated, below that",
                limits.mutation.score, limits.mutation.minimum_mutants
            )
        },
    );
    let files = match reports::find(&reports.join("mutation"), &["json"]) {
        Ok(files) => files,
        Err(error) => {
            return Ok(entry
                .measured(Status::Fail, "unreadable mutation report", threshold)
                .with_evidence(vec![error.to_string()]));
        }
    };
    let mut parsed = Vec::with_capacity(files.len());
    for file in &files {
        match reports::mutation(file) {
            Ok(report) => parsed.push(report),
            Err(error) => {
                return Ok(entry
                    .measured(Status::Fail, "unreadable mutation report", threshold)
                    .with_evidence(vec![error.to_string()]));
            }
        }
    }
    let Some(limits) = limits else {
        return Ok(entry.measured(Status::Skip, "no tier, so no mutation threshold", threshold));
    };
    let scope = Globs::new(&thresholds.mutation_scope)?;
    if let Some(changed_map) = changed
        && !changed_map.keys().any(|path| scope.matches(path))
    {
        return Ok(entry
            .measured(
                Status::Skip,
                "no changed lines in the mutation scope",
                threshold,
            )
            .with_evidence(vec![
                "no changed file matches mutation_scope in quality/thresholds.yaml".to_owned(),
            ]));
    }
    if parsed.is_empty() {
        return Ok(entry.measured(
            missing(state),
            missing_metric(state, "no mutation-testing JSON under reports/mutation"),
            threshold,
        ));
    }
    let mut detected = 0usize;
    let mut survivors = Vec::new();
    let mut outside = 0usize;
    for report in &parsed {
        for (path, mutants) in report.files.iter().filter(|(path, _)| scope.matches(path)) {
            for mutant in &mutants.mutants {
                if !on_changed_line(changed, path, mutant.location.start.line) {
                    outside += 1;
                    continue;
                }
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
    let lines = match changed {
        None => "HEAD is the base, so every line counts as changed".to_owned(),
        Some(_) => format!("{outside} mutants off the changed lines are not counted"),
    };
    let total = detected + survivors.len();
    if total == 0 {
        return Ok(entry
            .measured(
                Status::Skip,
                "no mutants on changed lines in the mutation scope",
                threshold,
            )
            .with_evidence(vec![lines]));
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
    evidence.push(lines);
    let mut entry = entry
        .measured(status, metric, threshold)
        .with_evidence(evidence);
    entry.survivors = survivors;
    Ok(entry)
}

fn on_changed_line(changed: &ChangedLines, path: &str, line: usize) -> bool {
    changed
        .as_ref()
        .is_none_or(|changed| changed.get(path).is_some_and(|lines| lines.contains(&line)))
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

    fn case_named(name: &str, result: CaseResult) -> reports::JunitCase {
        reports::JunitCase {
            classname: "001-good/ac-3.spec.ts".into(),
            name: name.into(),
            result,
        }
    }

    fn case(result: CaseResult) -> reports::JunitCase {
        case_named("@AC-3 x", result)
    }

    #[test]
    fn a_later_failed_example_row_fails_the_outline() {
        let cases = [
            case_named("@AC-3 row 3", CaseResult::Passed),
            case_named(
                "@AC-3 row 2",
                CaseResult::Failed("expect(received).toBe(expected)".into()),
            ),
            case_named("@AC-3 row 1", CaseResult::Passed),
        ];
        let runs: Vec<_> = cases.iter().collect();
        let (result, rows) = scenario_result("good @AC-3", true, 3, &runs);
        assert_eq!(result, "row 2: failed: expect(received).toBe(expected)");
        assert_eq!(
            rows.iter()
                .map(|row| (row.scenario.as_str(), row.result.as_str()))
                .collect::<Vec<_>>(),
            [
                ("good @AC-3 row 1", "passed"),
                (
                    "good @AC-3 row 2",
                    "failed: expect(received).toBe(expected)"
                ),
                ("good @AC-3 row 3", "passed"),
            ]
        );
    }

    #[test]
    fn outline_requires_exact_row_set_and_accepts_out_of_order() {
        let out_of_order = [
            case_named("@AC-3 row 3", CaseResult::Passed),
            case_named("@AC-3 row 1", CaseResult::Passed),
            case_named("@AC-3 row 2", CaseResult::Passed),
        ];
        let runs: Vec<_> = out_of_order.iter().collect();
        let (result, rows) = scenario_result("good @AC-3", true, 3, &runs);
        assert_eq!(result, "passed");
        assert_eq!(
            rows.iter().map(|r| r.row).collect::<Vec<_>>(),
            vec![1, 2, 3]
        );

        let missing = [
            case_named("@AC-3 row 1", CaseResult::Passed),
            case_named("@AC-3 row 3", CaseResult::Passed),
        ];
        let runs: Vec<_> = missing.iter().collect();
        let (result, _) = scenario_result("good @AC-3", true, 3, &runs);
        assert!(result.contains("missing outline row"), "{result}");

        let duplicate = [
            case_named("@AC-3 row 1", CaseResult::Passed),
            case_named("@AC-3 row 1", CaseResult::Passed),
            case_named("@AC-3 row 2", CaseResult::Passed),
        ];
        let runs: Vec<_> = duplicate.iter().collect();
        let (result, _) = scenario_result("good @AC-3", true, 2, &runs);
        assert!(result.contains("duplicate outline row"), "{result}");

        let unknown = [
            case_named("@AC-3 row 1", CaseResult::Passed),
            case_named("@AC-3 row 9", CaseResult::Passed),
        ];
        let runs: Vec<_> = unknown.iter().collect();
        let (result, _) = scenario_result("good @AC-3", true, 2, &runs);
        assert!(result.contains("unknown outline row"), "{result}");
    }

    #[test]
    fn a_plain_scenario_keeps_a_single_result() {
        let cases = [case(CaseResult::Passed)];
        let runs: Vec<_> = cases.iter().collect();
        assert_eq!(
            scenario_result("good @AC-1", false, 1, &runs),
            ("passed".to_owned(), Vec::new())
        );
        assert_eq!(
            scenario_result("good @AC-1", false, 1, &[]).0,
            "missing from the report"
        );
    }

    #[test]
    fn a_retirement_counts_only_when_its_replacement_ran_and_passed() {
        let retired = |replacement: Option<&str>, run: bool, result: &str| RetiredResult {
            scenario: "good @AC-1".into(),
            retired_by: "superseder".into(),
            replacement: replacement.map(Into::into),
            run,
            result: result.into(),
        };
        assert!(retired(Some("t.spec.ts"), true, "passed").replaced());
        assert!(!retired(Some("t.spec.ts"), true, "failed: boom").replaced());
        assert!(!retired(Some("t.spec.ts"), false, "not in the report").replaced());
        assert!(!retired(None, false, "not in the report").replaced());
    }

    #[test]
    fn a_missing_report_fails_once_the_spec_is_tested() {
        assert_eq!(missing(State::Approved), Status::Skip);
        assert_eq!(missing(State::Tested), Status::Fail);
        assert_eq!(missing(State::Delivered), Status::Fail);
    }

    #[test]
    fn mutants_count_only_on_changed_lines() {
        let changed: ChangedLines =
            Some([("services/a/domain/x.rs".to_owned(), [4, 5].into())].into());
        assert!(on_changed_line(&changed, "services/a/domain/x.rs", 4));
        assert!(!on_changed_line(&changed, "services/a/domain/x.rs", 6));
        assert!(!on_changed_line(&changed, "services/a/domain/y.rs", 4));
        assert!(on_changed_line(&None, "services/a/domain/y.rs", 4));
    }

    #[test]
    fn ten_checks_make_a_scorecard() {
        let unique: std::collections::BTreeSet<_> = CHECKS.iter().collect();
        assert_eq!(unique.len(), 10);
    }

    #[test]
    fn red_proof_fails_missing_lock_for_delivered_and_tested_specs_except_000_boot() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("tests/acceptance/node_modules/@playwright/test"))
            .unwrap();
        std::fs::write(
            root.join("tests/acceptance/node_modules/@playwright/test/package.json"),
            r#"{"version":"1.65.2"}"#,
        )
        .unwrap();
        std::fs::create_dir_all(root.join("specs/001-good")).unwrap();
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
                "base",
            ],
        )
        .unwrap();
        let base_sha = git::resolve(root, "HEAD").unwrap();

        let lock = Lock {
            version: 1,
            spec: "001-good".into(),
            base: base_sha.clone(),
            runner: "@playwright/test 1.65.2".into(),
            harness: BTreeMap::new(),
            tests: Vec::new(),
            retires: Vec::new(),
            support: BTreeMap::new(),
        };
        std::fs::write(
            root.join("specs/001-good/acceptance.lock"),
            serde_json::to_string_pretty(&lock).unwrap(),
        )
        .unwrap();
        git::run(root, &["add", "specs/001-good/acceptance.lock"]).unwrap();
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
                "add lock",
            ],
        )
        .unwrap();
        let locked_base = git::resolve(root, "HEAD").unwrap();

        let repo = Repo::new(root.to_path_buf(), None);
        let iso_dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(iso_dir.path().join(".git/aperture")).unwrap();
        std::fs::write(iso_dir.path().join(repo::ISOLATED_METADATA), "{}").unwrap();
        let iso_repo = Repo::new(iso_dir.path().to_path_buf(), None);

        let boot = SpecDir::parse("000-boot").unwrap();
        let delivery = SpecDir::parse("001-delivery-tooling").unwrap();
        let approved = SpecDir::parse("002-sign-in").unwrap();
        assert_eq!(
            red_proof(
                &repo,
                &boot,
                Some(&locked_base),
                &locked_base,
                State::Delivered,
                true
            )
            .unwrap()
            .status,
            Status::Skip
        );
        assert_eq!(
            red_proof(
                &repo,
                &approved,
                Some(&locked_base),
                &locked_base,
                State::Approved,
                true
            )
            .unwrap()
            .status,
            Status::Skip
        );
        std::fs::create_dir_all(iso_dir.path().join("tests/acceptance/002-sign-in")).unwrap();
        std::fs::write(
            iso_dir
                .path()
                .join("tests/acceptance/002-sign-in/ac-1.spec.ts"),
            "test('@AC-1', () => {});\n",
        )
        .unwrap();
        assert_eq!(
            red_proof(
                &iso_repo,
                &approved,
                Some(&locked_base),
                &locked_base,
                State::Approved,
                true
            )
            .unwrap()
            .status,
            Status::Skip
        );
        std::fs::create_dir_all(root.join("tests/acceptance/002-sign-in")).unwrap();
        std::fs::write(
            root.join("tests/acceptance/002-sign-in/ac-1.spec.ts"),
            "test('@AC-1', () => {});\n",
        )
        .unwrap();
        assert_eq!(
            red_proof(
                &repo,
                &approved,
                Some(&locked_base),
                &locked_base,
                State::Approved,
                true
            )
            .unwrap()
            .status,
            Status::Fail
        );
        assert_eq!(
            red_proof(
                &repo,
                &delivery,
                Some(&locked_base),
                &locked_base,
                State::Delivered,
                true
            )
            .unwrap()
            .status,
            Status::Fail
        );
        std::fs::create_dir_all(root.join("specs/001-delivery-tooling")).unwrap();
        std::fs::write(
            root.join("specs/001-delivery-tooling/acceptance.lock"),
            serde_json::to_string_pretty(&lock).unwrap(),
        )
        .unwrap();
        let waived = red_proof(
            &repo,
            &delivery,
            Some(&locked_base),
            &locked_base,
            State::Delivered,
            true,
        )
        .unwrap();
        assert_eq!(waived.status, Status::Skip);
        assert!(waived.metric.contains("waived"), "{}", waived.metric);
        assert!(
            waived.evidence.iter().any(|e| e.contains(&lock.base)),
            "{:?}",
            waived.evidence
        );
        std::fs::remove_file(root.join(delivery.lock())).unwrap();

        let normal = SpecDir::parse("001-good").unwrap();
        std::fs::write(root.join("README.md"), "product change\n").unwrap();
        git::run(root, &["add", "README.md"]).unwrap();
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
                "product only",
            ],
        )
        .unwrap();
        let reused = red_proof(
            &repo,
            &normal,
            Some(&locked_base),
            &locked_base,
            State::Delivered,
            true,
        )
        .unwrap();
        assert_eq!(reused.status, Status::Pass, "{reused:?}");

        let no_base =
            red_proof(&repo, &normal, None, &locked_base, State::Delivered, true).unwrap();
        assert_eq!(no_base.status, Status::Fail, "{no_base:?}");
        assert!(
            no_base
                .evidence
                .iter()
                .any(|e| e.contains("no explicit --base")),
            "{:?}",
            no_base.evidence
        );

        std::fs::create_dir_all(root.join("tests/acceptance/_harness")).unwrap();
        std::fs::write(
            root.join("tests/acceptance/_harness/suite.ts"),
            "// changed\n",
        )
        .unwrap();
        git::run(root, &["add", "tests/acceptance/_harness/suite.ts"]).unwrap();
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
                "change harness upstream",
            ],
        )
        .unwrap();
        let upstream_dirty = git::resolve(root, "HEAD").unwrap();
        let dirty_input = red_proof(
            &repo,
            &normal,
            Some(&upstream_dirty),
            &upstream_dirty,
            State::Delivered,
            true,
        )
        .unwrap();
        assert_eq!(dirty_input.status, Status::Fail, "{dirty_input:?}");
        assert!(
            dirty_input
                .evidence
                .iter()
                .any(|e| e.contains("relevant RED inputs changed")),
            "{:?}",
            dirty_input.evidence
        );
    }

    #[test]
    fn unit_counts_only_executed_tests_and_keeps_skips_separate() {
        let dir = tempfile::tempdir().unwrap();
        let unit_dir = dir.path().join("unit");
        std::fs::create_dir_all(&unit_dir).unwrap();
        std::fs::write(
            unit_dir.join("some-skipped.xml"),
            r#"<testsuites><testsuite name="u">
              <testcase classname="a" name="t1"/>
              <testcase classname="a" name="t2"/>
              <testcase classname="a" name="t3"><skipped/></testcase>
            </testsuite></testsuites>"#,
        )
        .unwrap();
        let entry = unit(dir.path(), State::Delivered).unwrap();
        assert_eq!(entry.status, Status::Pass);
        assert_eq!(entry.metric, "2 of 2 executed passed (1 skipped)");

        std::fs::write(
            unit_dir.join("some-skipped.xml"),
            r#"<testsuites><testsuite name="u">
              <testcase classname="a" name="t1"><skipped/></testcase>
            </testsuite></testsuites>"#,
        )
        .unwrap();
        let delivered_all_skip = unit(dir.path(), State::Delivered).unwrap();
        assert_eq!(delivered_all_skip.status, Status::Fail);
        assert!(delivered_all_skip.metric.contains("1 skipped"));
        let approved_all_skip = unit(dir.path(), State::Approved).unwrap();
        assert_eq!(approved_all_skip.status, Status::Skip);
    }

    #[test]
    fn acceptance_rerun_includes_active_cross_spec_replacements() {
        let good = SpecDir::parse("001-good").unwrap();
        let sup = SpecDir::parse("011-superseder").unwrap();
        let sup_doc = SpecDoc::from_parts(
            sup,
            "# 011\n\n## Supersedes\n\n- `good @AC-1`. Replaced by `@AC-1`.\n".into(),
            None,
            crate::scenarios::Parsed {
                scenarios: vec![crate::scenarios::Scenario {
                    title: "Replacement".into(),
                    line: 10,
                    tags: vec!["@AC-1".into()],
                    outline: false,
                    examples: 0,
                    steps: vec![],
                }],
                errors: vec![],
            },
        );
        let sup_lock = Lock {
            version: 1,
            spec: "011-superseder".into(),
            base: "a".repeat(40),
            runner: "@playwright/test 1.65.2".into(),
            harness: BTreeMap::new(),
            tests: vec![crate::lock::LockedTest {
                file: "tests/acceptance/011-superseder/ac-1-rep.spec.ts".into(),
                scenario: "@AC-1".into(),
                sha256: "b".repeat(64),
            }],
            retires: vec![crate::lock::Retired {
                scenario: "good @AC-1".into(),
                file: "tests/acceptance/001-good/ac-1.spec.ts".into(),
                sha256: "c".repeat(64),
                replacement: Some("tests/acceptance/011-superseder/ac-1-rep.spec.ts".into()),
            }],
            support: BTreeMap::new(),
        };
        let targets = replacement_targets_from(&good, &[(sup_doc, Some(sup_lock))]);
        assert_eq!(targets, ["011-superseder/ac-1-rep.spec.ts"]);
        let rerun = format_acceptance_rerun(&good, &targets, "main", Path::new("reports"));
        assert!(!rerun.contains("rm -rf"), "{rerun}");
        assert!(!rerun.contains("$reports/reruns"), "{rerun}");
        assert!(
            rerun.contains(
                "reports='reports' && case \"$reports\" in /*) ;; *) reports=\"$PWD/$reports\" ;; esac && tmp=${TMPDIR:-/tmp} && run=$(mktemp -d \"${tmp%/}/aperture-rerun.XXXXXX\")"
            ),
            "{rerun}"
        );
        assert!(
            rerun.contains("'001-good/' '011-superseder/ac-1-rep\\.spec\\.ts' --reporter=junit"),
            "{rerun}"
        );
        assert!(
            rerun.contains("PLAYWRIGHT_JUNIT_OUTPUT_FILE=\"$run/acceptance/junit.xml\"")
                && rerun.contains("--base 'main'")
                && rerun.contains("--reports \"$run\""),
            "{rerun}"
        );
    }

    #[test]
    fn acceptance_rerun_shell_quotes_targets_including_apostrophes() {
        let good = SpecDir::parse("001-good").unwrap();
        let targets = vec!["011-sup/it's a test.spec.ts".to_owned()];
        let rerun = format_acceptance_rerun(&good, &targets, "main", Path::new("reports"));
        assert!(!rerun.contains("rm -rf"), "{rerun}");
        assert!(
            rerun.contains("'001-good/' '011-sup/it'\\''s a test\\.spec\\.ts' --reporter=junit"),
            "{rerun}"
        );
    }

    #[test]
    fn acceptance_rerun_preserves_custom_base_and_quoted_reports_path() {
        let good = SpecDir::parse("001-good").unwrap();
        let rerun = format_acceptance_rerun(
            &good,
            &[],
            "release/it's-1",
            Path::new("/tmp/my evidence/it's here"),
        );
        assert!(
            rerun.contains("reports='/tmp/my evidence/it'\\''s here'"),
            "{rerun}"
        );
        assert!(
            rerun.contains("aperture dev verify spec '001-good' --base 'release/it'\\''s-1' --json --reports \"$run\""),
            "{rerun}"
        );
    }

    #[test]
    fn mutation_skips_without_report_when_no_changed_file_is_in_scope() {
        let dir = tempfile::tempdir().unwrap();
        let thresholds = Thresholds {
            tiers: [(
                "1".to_owned(),
                crate::rules::TierThresholds {
                    mutation: crate::rules::MutationThreshold {
                        score: 70.0,
                        minimum_mutants: 10,
                    },
                    new_flaky_acceptance_tests: 0,
                    verifiers: 1,
                    verifier_model_family: "any".into(),
                    human_code_read: "always".into(),
                },
            )]
            .into(),
            mutation_scope: vec!["**/domain/**".into(), "**/application/**".into()],
            static_analysis: crate::rules::StaticAnalysis { max_errors: 0 },
        };
        let docs_only: ChangedLines = Some([("README.md".to_owned(), [1].into())].into());
        let entry = mutation(
            dir.path(),
            &thresholds,
            Some(1),
            "001-good",
            State::Delivered,
            &docs_only,
        )
        .unwrap();
        assert_eq!(entry.status, Status::Skip);

        let in_scope: ChangedLines =
            Some([("services/a/domain/x.rs".to_owned(), [1].into())].into());
        let missing_entry = mutation(
            dir.path(),
            &thresholds,
            Some(1),
            "001-good",
            State::Delivered,
            &in_scope,
        )
        .unwrap();
        assert_eq!(missing_entry.status, Status::Fail);
    }

    #[test]
    fn outline_parses_row_id_after_scenario_tag_and_ignores_description_rows() {
        let cases = [
            case_named("@AC-3 row 1 displays the label row 9", CaseResult::Passed),
            case_named("@AC-3 row 2 mentions row 1", CaseResult::Passed),
        ];
        let runs: Vec<_> = cases.iter().collect();
        let (result, rows) = scenario_result("good @AC-3", true, 2, &runs);
        assert_eq!(result, "passed");
        assert_eq!(rows.iter().map(|r| r.row).collect::<Vec<_>>(), vec![1, 2]);

        let description_only = [
            case_named("@AC-3 displays the label row 1", CaseResult::Passed),
            case_named("@AC-3 row 2", CaseResult::Passed),
        ];
        let runs: Vec<_> = description_only.iter().collect();
        let (result, _) = scenario_result("good @AC-3", true, 2, &runs);
        assert!(result.contains("unknown outline row"), "{result}");

        let duplicate = [
            case_named("@AC-3 row 1 first", CaseResult::Passed),
            case_named("@AC-3 row 1 second", CaseResult::Passed),
        ];
        let runs: Vec<_> = duplicate.iter().collect();
        let (result, _) = scenario_result("good @AC-3", true, 2, &runs);
        assert!(result.contains("duplicate outline row"), "{result}");
    }

    #[test]
    fn retirement_chain_resolves_to_terminal_replacement_for_rerun() {
        let a = SpecDir::parse("001-good").unwrap();
        let b = SpecDir::parse("011-superseder").unwrap();
        let c = SpecDir::parse("012-final").unwrap();
        let b_doc = SpecDoc::from_parts(
            b,
            "# 011\n\n## Supersedes\n\n- `good @AC-1`. Replaced by `@AC-1`.\n".into(),
            None,
            crate::scenarios::Parsed {
                scenarios: vec![crate::scenarios::Scenario {
                    title: "B".into(),
                    line: 10,
                    tags: vec!["@AC-1".into()],
                    outline: false,
                    examples: 0,
                    steps: vec![],
                }],
                errors: vec![],
            },
        );
        let b_lock = Lock {
            version: 1,
            spec: "011-superseder".into(),
            base: "a".repeat(40),
            runner: "@playwright/test 1.65.2".into(),
            harness: BTreeMap::new(),
            tests: vec![crate::lock::LockedTest {
                file: "tests/acceptance/011-superseder/ac-1-b.spec.ts".into(),
                scenario: "@AC-1".into(),
                sha256: "b".repeat(64),
            }],
            retires: vec![crate::lock::Retired {
                scenario: "good @AC-1".into(),
                file: "tests/acceptance/001-good/ac-1.spec.ts".into(),
                sha256: "c".repeat(64),
                replacement: Some("tests/acceptance/011-superseder/ac-1-b.spec.ts".into()),
            }],
            support: BTreeMap::new(),
        };
        let c_doc = SpecDoc::from_parts(
            c,
            "# 012\n\n## Supersedes\n\n- `superseder @AC-1`. Replaced by `@AC-2`.\n".into(),
            None,
            crate::scenarios::Parsed {
                scenarios: vec![crate::scenarios::Scenario {
                    title: "C".into(),
                    line: 10,
                    tags: vec!["@AC-2".into()],
                    outline: false,
                    examples: 0,
                    steps: vec![],
                }],
                errors: vec![],
            },
        );
        let c_lock = Lock {
            version: 1,
            spec: "012-final".into(),
            base: "a".repeat(40),
            runner: "@playwright/test 1.65.2".into(),
            harness: BTreeMap::new(),
            tests: vec![crate::lock::LockedTest {
                file: "tests/acceptance/012-final/ac-2-c.spec.ts".into(),
                scenario: "@AC-2".into(),
                sha256: "d".repeat(64),
            }],
            retires: vec![crate::lock::Retired {
                scenario: "superseder @AC-1".into(),
                file: "tests/acceptance/011-superseder/ac-1-b.spec.ts".into(),
                sha256: "b".repeat(64),
                replacement: Some("tests/acceptance/012-final/ac-2-c.spec.ts".into()),
            }],
            support: BTreeMap::new(),
        };
        let targets = replacement_targets_from(&a, &[(b_doc, Some(b_lock)), (c_doc, Some(c_lock))]);
        assert_eq!(targets, ["012-final/ac-2-c.spec.ts"]);
    }

    #[test]
    fn dirty_checkout_marks_scorecard_stale() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("specs/001-good")).unwrap();
        std::fs::write(root.join("specs/001-good/spec.md"), "# 001\n").unwrap();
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
        let spec = SpecDir::parse("001-good").unwrap();
        let card = Scorecard {
            spec: Some("001-good".into()),
            state: Some("approved".into()),
            tier: Some(1),
            commit: head.clone(),
            base: head.clone(),
            environment: "local".into(),
            status: Status::Pass,
            entries: vec![],
        };
        assert!(card.staleness(&repo, &spec, &head).unwrap().is_none());

        std::fs::write(root.join("specs/001-good/spec.md"), "# edited\n").unwrap();
        let stale = card.staleness(&repo, &spec, &head).unwrap();
        assert!(
            stale.as_deref().is_some_and(|msg| msg.contains("dirty")),
            "{stale:?}"
        );
    }

    #[test]
    fn dirty_checked_paths_reports_tracked_changes_under_reports() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("reports")).unwrap();
        std::fs::write(root.join("reports/tracked.txt"), "v1\n").unwrap();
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
        let repo = Repo::new(root.to_path_buf(), None);
        assert!(dirty_checked_paths(&repo).unwrap().is_empty());

        std::fs::write(root.join("reports/tracked.txt"), "v2\n").unwrap();
        let dirty = dirty_checked_paths(&repo).unwrap();
        assert_eq!(dirty, ["reports/tracked.txt"]);
        assert!(ensure_clean_checkout(&repo).is_err());
    }

    #[test]
    fn verify_checkout_stable_rejects_edits_after_head_capture() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("specs/001-good")).unwrap();
        std::fs::write(root.join("specs/001-good/spec.md"), "# 001\n").unwrap();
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
        assert!(verify_checkout_stable(&repo, &head).is_ok());

        std::fs::write(root.join("specs/001-good/spec.md"), "# edited\n").unwrap();
        let err = verify_checkout_stable(&repo, &head).unwrap_err();
        assert!(err.to_string().contains("uncommitted changes"), "{err}");
    }

    #[test]
    fn dirty_checked_paths_and_staleness_detect_staged_edit_restored_in_worktree() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("specs/001-good")).unwrap();
        std::fs::write(root.join("specs/001-good/spec.md"), "# 001\n").unwrap();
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
        let spec = SpecDir::parse("001-good").unwrap();
        let card = Scorecard {
            spec: Some(spec.name.clone()),
            state: Some("approved".into()),
            tier: Some(1),
            commit: head.clone(),
            base: head.clone(),
            environment: "local".into(),
            status: Status::Pass,
            entries: vec![],
        };
        assert!(card.staleness(&repo, &spec, &head).unwrap().is_none());

        std::fs::write(root.join("specs/001-good/spec.md"), "# staged\n").unwrap();
        git::run(root, &["add", "specs/001-good/spec.md"]).unwrap();
        std::fs::write(root.join("specs/001-good/spec.md"), "# 001\n").unwrap();

        assert_eq!(
            dirty_checked_paths(&repo).unwrap(),
            ["specs/001-good/spec.md"]
        );
        assert!(ensure_clean_checkout(&repo).is_err());
        let stale = card.staleness(&repo, &spec, &head).unwrap();
        assert!(
            stale.as_deref().is_some_and(|msg| msg.contains("dirty")),
            "{stale:?}"
        );
    }

    #[test]
    fn changed_lines_at_reads_pinned_head_not_live_head() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        git::run(root, &["init", "--quiet", "--initial-branch=main"]).unwrap();
        let commit = |msg: &str| {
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
                    msg,
                ],
            )
            .unwrap();
            git::resolve(root, "HEAD").unwrap()
        };
        std::fs::write(root.join("base.rs"), "fn base() {}\n").unwrap();
        let a = commit("a");
        std::fs::write(root.join("feat.rs"), "fn feat() {}\n").unwrap();
        let b = commit("b");
        std::fs::write(root.join("later.rs"), "fn later() {}\n").unwrap();
        let _c = commit("c");

        let repo = Repo::new(root.to_path_buf(), None);
        let changed = changed_lines_at(&repo, &a, &b).unwrap().unwrap();
        assert!(changed.contains_key("feat.rs"), "{changed:?}");
        assert!(!changed.contains_key("later.rs"), "{changed:?}");
    }

    #[test]
    fn verify_checkout_stable_rejects_head_movement_to_clean_commit() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("specs/001-good")).unwrap();
        std::fs::write(root.join("specs/001-good/spec.md"), "# 001\n").unwrap();
        git::run(root, &["init", "--quiet", "--initial-branch=main"]).unwrap();
        let commit = |msg: &str| {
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
                    msg,
                ],
            )
            .unwrap();
            git::resolve(root, "HEAD").unwrap()
        };
        let a = commit("a");
        let repo = Repo::new(root.to_path_buf(), None);
        std::fs::write(root.join("specs/001-good/verification.md"), "# ok\n").unwrap();
        let _b = commit("b");

        let err = verify_checkout_stable(&repo, &a).unwrap_err();
        assert!(err.to_string().contains("HEAD moved"), "{err}");
    }

    #[test]
    fn acceptance_rerun_escapes_regex_metacharacters_in_targets() {
        let good = SpecDir::parse("001-good").unwrap();
        let targets = vec!["011-sup/note[1].spec.ts".to_owned()];
        let rerun = format_acceptance_rerun(&good, &targets, "main", Path::new("reports"));
        assert!(
            rerun.contains("'001-good/' '011-sup/note\\[1\\]\\.spec\\.ts' --reporter=junit"),
            "{rerun}"
        );
    }

    #[test]
    fn acceptance_rerun_preserves_other_reports_and_verifies_junit_on_failure() {
        let good = SpecDir::parse("001-good").unwrap();
        let rerun = format_acceptance_rerun(&good, &[], "abc123", Path::new("/tmp/evidence"));
        assert!(
            rerun.contains("reports='/tmp/evidence' && case \"$reports\" in /*) ;; *) reports=\"$PWD/$reports\" ;; esac"),
            "{rerun}"
        );
        assert!(
            rerun.contains("for d in unit sarif mutation; do if [ -d \"$reports/$d\" ]; then ln -s \"$reports/$d\" \"$run/$d\"; fi; done"),
            "{rerun}"
        );
        assert!(
            !rerun.contains("--reporter=junit && aperture dev verify spec"),
            "{rerun}"
        );
        assert!(
            rerun.contains("rc=$?; if [ -s \"$run/acceptance/junit.xml\" ]; then aperture dev verify spec '001-good' --base 'abc123' --json --reports \"$run\"; vrc=$?; if [ \"$rc\" -ne 0 ]; then exit \"$rc\"; fi; exit \"$vrc\"; else if [ \"$rc\" -ne 0 ]; then exit \"$rc\"; fi; exit 1; fi"),
            "{rerun}"
        );
    }

    #[test]
    fn invalid_retirement_link_is_not_treated_as_active_terminal_replacement() {
        let a = SpecDir::parse("001-good").unwrap();
        let b = SpecDir::parse("011-superseder").unwrap();
        let c = SpecDir::parse("012-final").unwrap();
        let b_doc = SpecDoc::from_parts(
            b,
            "# 011\n\n## Supersedes\n\n- `good @AC-1`. Replaced by `@AC-1`.\n".into(),
            None,
            crate::scenarios::Parsed {
                scenarios: vec![crate::scenarios::Scenario {
                    title: "B".into(),
                    line: 10,
                    tags: vec!["@AC-1".into()],
                    outline: false,
                    examples: 0,
                    steps: vec![],
                }],
                errors: vec![],
            },
        );
        let b_lock = Lock {
            version: 1,
            spec: "011-superseder".into(),
            base: "a".repeat(40),
            runner: "@playwright/test 1.65.2".into(),
            harness: BTreeMap::new(),
            tests: vec![crate::lock::LockedTest {
                file: "tests/acceptance/011-superseder/ac-1-b.spec.ts".into(),
                scenario: "@AC-1".into(),
                sha256: "b".repeat(64),
            }],
            retires: vec![crate::lock::Retired {
                scenario: "good @AC-1".into(),
                file: "tests/acceptance/001-good/ac-1.spec.ts".into(),
                sha256: "c".repeat(64),
                replacement: Some("tests/acceptance/011-superseder/ac-1-b.spec.ts".into()),
            }],
            support: BTreeMap::new(),
        };
        let c_doc = SpecDoc::from_parts(
            c,
            "# 012\n\n## Supersedes\n\n- `superseder @AC-1`. Replaced by `@AC-2`.\n".into(),
            None,
            crate::scenarios::Parsed {
                scenarios: vec![crate::scenarios::Scenario {
                    title: "C".into(),
                    line: 10,
                    tags: vec!["@AC-2".into()],
                    outline: false,
                    examples: 0,
                    steps: vec![],
                }],
                errors: vec![],
            },
        );
        let c_lock = Lock {
            version: 1,
            spec: "012-final".into(),
            base: "a".repeat(40),
            runner: "@playwright/test 1.65.2".into(),
            harness: BTreeMap::new(),
            tests: Vec::new(),
            retires: vec![crate::lock::Retired {
                scenario: "superseder @AC-1".into(),
                file: "tests/acceptance/011-superseder/ac-1-b.spec.ts".into(),
                sha256: "b".repeat(64),
                replacement: Some("tests/acceptance/012-final/ac-2-c.spec.ts".into()),
            }],
            support: BTreeMap::new(),
        };
        let others = vec![(b_doc, Some(b_lock)), (c_doc, Some(c_lock))];
        let targets = replacement_targets_from(&a, &others);
        assert!(targets.is_empty(), "{targets:?}");

        let first = ActiveReplacement {
            spec: &others[0].0.dir,
            doc: &others[0].0,
            tag: "@AC-1".into(),
            file: "tests/acceptance/011-superseder/ac-1-b.spec.ts".into(),
        };
        match terminal_replacement(first, &others) {
            TerminalReplacement::Invalid(reason) => {
                assert!(reason.contains("012-final"), "{reason}");
            }
            TerminalReplacement::Active(active) => {
                panic!("expected invalid chain, got active {}", active.file);
            }
            TerminalReplacement::Circular => panic!("expected invalid chain, got circular"),
        }
    }

    #[test]
    fn ambiguous_retirement_chain_is_rejected_at_start_and_hops() {
        let a = SpecDir::parse("001-good").unwrap();
        let b = SpecDir::parse("011-superseder").unwrap();
        let c = SpecDir::parse("012-branch-c").unwrap();
        let d = SpecDir::parse("013-branch-d").unwrap();
        let make_spec = |dir: SpecDir,
                         supersedes: &str,
                         tag: &str,
                         file: &str,
                         retired: crate::lock::Retired| {
            let doc = SpecDoc::from_parts(
                dir.clone(),
                format!("# {}\n\n## Supersedes\n\n- {supersedes}\n", dir.number),
                None,
                crate::scenarios::Parsed {
                    scenarios: vec![crate::scenarios::Scenario {
                        title: dir.slug.clone(),
                        line: 10,
                        tags: vec![tag.into()],
                        outline: false,
                        examples: 0,
                        steps: vec![],
                    }],
                    errors: vec![],
                },
            );
            let lock = Lock {
                version: 1,
                spec: dir.name,
                base: "a".repeat(40),
                runner: "@playwright/test 1.65.2".into(),
                harness: BTreeMap::new(),
                tests: vec![crate::lock::LockedTest {
                    file: file.into(),
                    scenario: tag.into(),
                    sha256: "b".repeat(64),
                }],
                retires: vec![retired],
                support: BTreeMap::new(),
            };
            (doc, Some(lock))
        };

        let b_pair = make_spec(
            b,
            "`good @AC-1`. Replaced by `@AC-1`.",
            "@AC-1",
            "tests/acceptance/011-superseder/ac-1-b.spec.ts",
            crate::lock::Retired {
                scenario: "good @AC-1".into(),
                file: "tests/acceptance/001-good/ac-1.spec.ts".into(),
                sha256: "c".repeat(64),
                replacement: Some("tests/acceptance/011-superseder/ac-1-b.spec.ts".into()),
            },
        );
        let c_pair = make_spec(
            c.clone(),
            "`superseder @AC-1`. Replaced by `@AC-2`.",
            "@AC-2",
            "tests/acceptance/012-branch-c/ac-2.spec.ts",
            crate::lock::Retired {
                scenario: "superseder @AC-1".into(),
                file: "tests/acceptance/011-superseder/ac-1-b.spec.ts".into(),
                sha256: "b".repeat(64),
                replacement: Some("tests/acceptance/012-branch-c/ac-2.spec.ts".into()),
            },
        );
        let d_pair = make_spec(
            d.clone(),
            "`superseder @AC-1`. Replaced by `@AC-3`.",
            "@AC-3",
            "tests/acceptance/013-branch-d/ac-3.spec.ts",
            crate::lock::Retired {
                scenario: "superseder @AC-1".into(),
                file: "tests/acceptance/011-superseder/ac-1-b.spec.ts".into(),
                sha256: "b".repeat(64),
                replacement: Some("tests/acceptance/013-branch-d/ac-3.spec.ts".into()),
            },
        );
        let hop_conflict = vec![b_pair, c_pair, d_pair];
        assert!(replacement_targets_from(&a, &hop_conflict).is_empty());
        let passing_c = [reports::JunitCase {
            classname: "012-branch-c/ac-2.spec.ts".into(),
            name: "@AC-2".into(),
            result: CaseResult::Passed,
        }];
        let retired = retirements_from(&a, &hop_conflict, &passing_c);
        assert_eq!(retired.len(), 1);
        assert!(!retired[0].replaced());
        assert!(
            retired[0].result.contains("ambiguous retirement"),
            "{:?}",
            retired[0]
        );

        let c_direct = make_spec(
            c,
            "`good @AC-1`. Replaced by `@AC-2`.",
            "@AC-2",
            "tests/acceptance/012-branch-c/ac-2.spec.ts",
            crate::lock::Retired {
                scenario: "good @AC-1".into(),
                file: "tests/acceptance/001-good/ac-1.spec.ts".into(),
                sha256: "c".repeat(64),
                replacement: Some("tests/acceptance/012-branch-c/ac-2.spec.ts".into()),
            },
        );
        let d_direct = make_spec(
            d,
            "`good @AC-1`. Replaced by `@AC-3`.",
            "@AC-3",
            "tests/acceptance/013-branch-d/ac-3.spec.ts",
            crate::lock::Retired {
                scenario: "good @AC-1".into(),
                file: "tests/acceptance/001-good/ac-1.spec.ts".into(),
                sha256: "c".repeat(64),
                replacement: Some("tests/acceptance/013-branch-d/ac-3.spec.ts".into()),
            },
        );
        let start_conflict = vec![c_direct, d_direct];
        assert!(replacement_targets_from(&a, &start_conflict).is_empty());
        let retired = retirements_from(&a, &start_conflict, &passing_c);
        assert_eq!(retired.len(), 1);
        assert!(!retired[0].replaced());
        assert!(
            retired[0].result.contains("ambiguous retirement"),
            "{:?}",
            retired[0]
        );
    }

    #[cfg(unix)]
    #[test]
    fn snapshot_repo_links_root_and_acceptance_node_modules_including_external_tooling() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("tests/acceptance")).unwrap();
        std::fs::write(root.join("package.json"), r#"{"name":"root"}"#).unwrap();
        std::fs::write(
            root.join("tests/acceptance/package.json"),
            r#"{"name":"acceptance"}"#,
        )
        .unwrap();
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

        std::fs::create_dir_all(root.join("node_modules/pkg")).unwrap();
        std::fs::write(
            root.join("node_modules/pkg/package.json"),
            r#"{"name":"pkg","version":"1.0.0","license":"MIT"}"#,
        )
        .unwrap();
        std::fs::create_dir_all(root.join("tests/acceptance/node_modules/@playwright/test"))
            .unwrap();
        std::fs::write(
            root.join("tests/acceptance/node_modules/@playwright/test/package.json"),
            r#"{"version":"1.65.2"}"#,
        )
        .unwrap();

        let repo = Repo::new(root.to_path_buf(), None);
        let (_snapshot, pinned) = snapshot_repo(&repo, &head).unwrap();
        assert!(
            pinned
                .root
                .join("node_modules")
                .symlink_metadata()
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert!(pinned.root.join("node_modules/pkg/package.json").exists());
        assert!(
            pinned
                .root
                .join("tests/acceptance/node_modules")
                .symlink_metadata()
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert!(
            pinned
                .root
                .join("tests/acceptance/node_modules/@playwright/test/package.json")
                .exists()
        );

        let tooling_dir = tempfile::tempdir().unwrap();
        let external_repo = Repo::new(root.to_path_buf(), Some(tooling_dir.path().to_path_buf()));
        let (_ext_snapshot, ext_pinned) = snapshot_repo(&external_repo, &head).unwrap();
        assert_eq!(ext_pinned.tooling, tooling_dir.path());
        assert!(
            ext_pinned
                .root
                .join("node_modules")
                .symlink_metadata()
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert!(
            ext_pinned
                .root
                .join("node_modules/pkg/package.json")
                .exists()
        );
        assert!(
            ext_pinned
                .root
                .join("tests/acceptance/node_modules")
                .symlink_metadata()
                .unwrap()
                .file_type()
                .is_symlink()
        );
    }

    #[cfg(unix)]
    #[test]
    fn snapshot_repo_preserves_tracked_paths_and_refuses_external_parent_symlink() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("node_modules")).unwrap();
        std::fs::write(root.join("node_modules/tracked.txt"), "tracked\n").unwrap();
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
        let (_snapshot, pinned) = snapshot_repo(&repo, &head).unwrap();
        assert!(
            !pinned
                .root
                .join("node_modules")
                .symlink_metadata()
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(
            std::fs::read_to_string(pinned.root.join("node_modules/tracked.txt")).unwrap(),
            "tracked\n"
        );

        let source_dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(source_dir.path().join("tests/acceptance/node_modules")).unwrap();
        let snapshot_dir = tempfile::tempdir().unwrap();
        let outside_dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(snapshot_dir.path().join("tests")).unwrap();
        std::os::unix::fs::symlink(
            outside_dir.path(),
            snapshot_dir.path().join("tests/acceptance"),
        )
        .unwrap();

        link_snapshot_node_modules(
            source_dir.path(),
            snapshot_dir.path(),
            &Path::new(repo::ACCEPTANCE).join("node_modules"),
        )
        .unwrap();
        assert!(
            outside_dir
                .path()
                .join("node_modules")
                .symlink_metadata()
                .is_err()
        );
    }

    #[test]
    fn outline_parses_row_id_when_earlier_tag_occurrence_has_no_row_marker() {
        let cases = [
            case_named(
                "Checks for @AC-3 › @AC-3 row 1 shows the greeting",
                CaseResult::Passed,
            ),
            case_named(
                "Checks for @AC-3 › @AC-3 row 2 shows the farewell",
                CaseResult::Passed,
            ),
        ];
        let runs: Vec<_> = cases.iter().collect();
        let (result, rows) = scenario_result("good @AC-3", true, 2, &runs);
        assert_eq!(result, "passed");
        assert_eq!(rows.iter().map(|r| r.row).collect::<Vec<_>>(), vec![1, 2]);

        let description_only = [
            case_named(
                "Checks for @AC-3 › @AC-3 shows the greeting for row 1",
                CaseResult::Passed,
            ),
            case_named(
                "Checks for @AC-3 › @AC-3 row 2 shows the farewell",
                CaseResult::Passed,
            ),
        ];
        let runs: Vec<_> = description_only.iter().collect();
        let (result, _) = scenario_result("good @AC-3", true, 2, &runs);
        assert!(result.contains("unknown outline row"), "{result}");
    }

    #[test]
    fn delivered_superseder_without_lock_invalidates_retirement_chain_and_rerun() {
        let a = SpecDir::parse("001-good").unwrap();
        let b = SpecDir::parse("011-superseder").unwrap();
        let c = SpecDir::parse("012-final").unwrap();
        let b_doc = SpecDoc::from_parts(
            b,
            "# 011\n\n## Supersedes\n\n- `good @AC-1`. Replaced by `@AC-1`.\n".into(),
            None,
            crate::scenarios::Parsed {
                scenarios: vec![crate::scenarios::Scenario {
                    title: "B".into(),
                    line: 10,
                    tags: vec!["@AC-1".into()],
                    outline: false,
                    examples: 0,
                    steps: vec![],
                }],
                errors: vec![],
            },
        );
        let b_lock = Lock {
            version: 1,
            spec: "011-superseder".into(),
            base: "a".repeat(40),
            runner: "@playwright/test 1.65.2".into(),
            harness: BTreeMap::new(),
            tests: vec![crate::lock::LockedTest {
                file: "tests/acceptance/011-superseder/ac-1-b.spec.ts".into(),
                scenario: "@AC-1".into(),
                sha256: "b".repeat(64),
            }],
            retires: vec![crate::lock::Retired {
                scenario: "good @AC-1".into(),
                file: "tests/acceptance/001-good/ac-1.spec.ts".into(),
                sha256: "c".repeat(64),
                replacement: Some("tests/acceptance/011-superseder/ac-1-b.spec.ts".into()),
            }],
            support: BTreeMap::new(),
        };
        let c_doc = SpecDoc::from_parts(
            c,
            "# 012\n\n## Supersedes\n\n- `superseder @AC-1`. Replaced by `@AC-2`.\n".into(),
            None,
            crate::scenarios::Parsed {
                scenarios: vec![crate::scenarios::Scenario {
                    title: "C".into(),
                    line: 10,
                    tags: vec!["@AC-2".into()],
                    outline: false,
                    examples: 0,
                    steps: vec![],
                }],
                errors: vec![],
            },
        );

        let others = vec![(b_doc, Some(b_lock)), (c_doc, None)];
        assert!(replacement_targets_from(&a, &others).is_empty());
        let passing_b = [reports::JunitCase {
            classname: "011-superseder/ac-1-b.spec.ts".into(),
            name: "@AC-1".into(),
            result: CaseResult::Passed,
        }];
        let retired = retirements_from(&a, &others, &passing_b);
        assert_eq!(retired.len(), 1);
        assert!(!retired[0].replaced());
        assert!(retired[0].result.contains("012-final"), "{:?}", retired[0]);
    }

    #[test]
    fn acceptance_rerun_keeps_mktemp_outside_reports_dir() {
        let good = SpecDir::parse("001-good").unwrap();
        let rerun = format_acceptance_rerun(&good, &[], "deadbeef", Path::new("fixtures/evidence"));
        assert!(rerun.contains("reports='fixtures/evidence'"), "{rerun}");
        assert!(!rerun.contains("$reports/reruns"), "{rerun}");
        assert!(
            rerun.contains(
                "tmp=${TMPDIR:-/tmp} && run=$(mktemp -d \"${tmp%/}/aperture-rerun.XXXXXX\")"
            ),
            "{rerun}"
        );
        assert!(
            rerun.contains("for d in unit sarif mutation; do if [ -d \"$reports/$d\" ]; then ln -s \"$reports/$d\" \"$run/$d\"; fi; done"),
            "{rerun}"
        );
        assert!(
            rerun.contains(
                "aperture dev verify spec '001-good' --base 'deadbeef' --json --reports \"$run\""
            ),
            "{rerun}"
        );
    }

    #[test]
    fn delivered_lock_validation_rejects_tampered_retired_and_replacement_digests() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("specs/001-good")).unwrap();
        std::fs::create_dir_all(root.join("specs/011-superseder")).unwrap();
        std::fs::create_dir_all(root.join("tests/acceptance/001-good")).unwrap();
        std::fs::create_dir_all(root.join("tests/acceptance/011-superseder")).unwrap();

        let good_test = root.join("tests/acceptance/001-good/ac-1.spec.ts");
        let rep_test = root.join("tests/acceptance/011-superseder/ac-1-rep.spec.ts");
        std::fs::write(&good_test, "test('@AC-1', () => {});\n").unwrap();
        std::fs::write(&rep_test, "test('@AC-1', () => {});\n").unwrap();
        let good_sha = crate::lock::sha256(&good_test).unwrap();
        let rep_sha = crate::lock::sha256(&rep_test).unwrap();

        let good_lock = Lock {
            version: 1,
            spec: "001-good".into(),
            base: "a".repeat(40),
            runner: "@playwright/test 1.65.2".into(),
            harness: BTreeMap::new(),
            tests: vec![crate::lock::LockedTest {
                file: "tests/acceptance/001-good/ac-1.spec.ts".into(),
                scenario: "@AC-1".into(),
                sha256: good_sha.clone(),
            }],
            retires: Vec::new(),
            support: BTreeMap::new(),
        };
        std::fs::write(
            root.join("specs/001-good/acceptance.lock"),
            serde_json::to_string_pretty(&good_lock).unwrap(),
        )
        .unwrap();

        let repo = Repo::new(root.to_path_buf(), None);
        let good = SpecDir::parse("001-good").unwrap();
        let make_sup_doc = || {
            SpecDoc::from_parts(
                SpecDir::parse("011-superseder").unwrap(),
                "# 011\n\n## Supersedes\n\n- `good @AC-1`. Replaced by `@AC-1`.\n".into(),
                None,
                crate::scenarios::Parsed {
                    scenarios: vec![crate::scenarios::Scenario {
                        title: "Replacement".into(),
                        line: 10,
                        tags: vec!["@AC-1".into()],
                        outline: false,
                        examples: 0,
                        steps: vec![],
                    }],
                    errors: vec![],
                },
            )
        };
        let valid_lock = Lock {
            version: 1,
            spec: "011-superseder".into(),
            base: "a".repeat(40),
            runner: "@playwright/test 1.65.2".into(),
            harness: BTreeMap::new(),
            tests: vec![crate::lock::LockedTest {
                file: "tests/acceptance/011-superseder/ac-1-rep.spec.ts".into(),
                scenario: "@AC-1".into(),
                sha256: rep_sha,
            }],
            retires: vec![crate::lock::Retired {
                scenario: "good @AC-1".into(),
                file: "tests/acceptance/001-good/ac-1.spec.ts".into(),
                sha256: good_sha,
                replacement: Some("tests/acceptance/011-superseder/ac-1-rep.spec.ts".into()),
            }],
            support: BTreeMap::new(),
        };

        let passing_rep = [reports::JunitCase {
            classname: "011-superseder/ac-1-rep.spec.ts".into(),
            name: "@AC-1".into(),
            result: CaseResult::Passed,
        }];

        let sup_doc = make_sup_doc();
        let valid = validate_delivered_lock(&repo, &sup_doc, valid_lock.clone()).unwrap();
        assert!(valid.is_some());
        let valid_others = vec![(make_sup_doc(), valid)];
        assert_eq!(
            replacement_targets_from(&good, &valid_others),
            ["011-superseder/ac-1-rep.spec.ts"]
        );
        let valid_retired = retirements_from(&good, &valid_others, &passing_rep);
        assert_eq!(valid_retired.len(), 1);
        assert!(valid_retired[0].replaced());

        let mut bad_retired_sha = valid_lock.clone();
        bad_retired_sha.retires[0].sha256 = "0".repeat(64);
        let rejected = validate_delivered_lock(&repo, &sup_doc, bad_retired_sha).unwrap();
        assert!(rejected.is_none());
        let rejected_others = vec![(make_sup_doc(), rejected)];
        assert!(replacement_targets_from(&good, &rejected_others).is_empty());
        let rejected_retired = retirements_from(&good, &rejected_others, &passing_rep);
        assert_eq!(rejected_retired.len(), 1);
        assert!(!rejected_retired[0].replaced());
        assert!(
            rejected_retired[0].result.contains("011-superseder"),
            "{:?}",
            rejected_retired[0]
        );

        let mut bad_rep_sha = valid_lock.clone();
        bad_rep_sha.tests[0].sha256 = "0".repeat(64);
        let rejected_rep = validate_delivered_lock(&repo, &sup_doc, bad_rep_sha).unwrap();
        assert!(rejected_rep.is_none());
        let rejected_rep_others = vec![(make_sup_doc(), rejected_rep)];
        assert!(replacement_targets_from(&good, &rejected_rep_others).is_empty());
        let rejected_rep_retired = retirements_from(&good, &rejected_rep_others, &passing_rep);
        assert_eq!(rejected_rep_retired.len(), 1);
        assert!(!rejected_rep_retired[0].replaced());

        let colocated_doc = SpecDoc::from_parts(
            SpecDir::parse("011-superseder").unwrap(),
            "# 011\n\n## Supersedes\n\n- `good @AC-1`. Replaced by `@AC-2`.\n".into(),
            None,
            crate::scenarios::Parsed {
                scenarios: vec![
                    crate::scenarios::Scenario {
                        title: "Other".into(),
                        line: 10,
                        tags: vec!["@AC-1".into()],
                        outline: false,
                        examples: 0,
                        steps: vec![],
                    },
                    crate::scenarios::Scenario {
                        title: "Replacement".into(),
                        line: 20,
                        tags: vec!["@AC-2".into()],
                        outline: false,
                        examples: 0,
                        steps: vec![],
                    },
                ],
                errors: vec![],
            },
        );
        let mut colocated_bad_target = valid_lock.clone();
        colocated_bad_target.tests = vec![
            crate::lock::LockedTest {
                file: "tests/acceptance/011-superseder/ac-1-rep.spec.ts".into(),
                scenario: "@AC-1".into(),
                sha256: valid_lock.tests[0].sha256.clone(),
            },
            crate::lock::LockedTest {
                file: "tests/acceptance/011-superseder/ac-1-rep.spec.ts".into(),
                scenario: "@AC-2".into(),
                sha256: "0".repeat(64),
            },
        ];
        assert!(
            validate_delivered_lock(&repo, &colocated_doc, colocated_bad_target)
                .unwrap()
                .is_none()
        );

        let mut colocated_good_target = valid_lock;
        colocated_good_target.tests = vec![
            crate::lock::LockedTest {
                file: "tests/acceptance/011-superseder/ac-1-rep.spec.ts".into(),
                scenario: "@AC-1".into(),
                sha256: "0".repeat(64),
            },
            crate::lock::LockedTest {
                file: "tests/acceptance/011-superseder/ac-1-rep.spec.ts".into(),
                scenario: "@AC-2".into(),
                sha256: colocated_good_target.tests[0].sha256.clone(),
            },
        ];
        assert!(
            validate_delivered_lock(&repo, &colocated_doc, colocated_good_target)
                .unwrap()
                .is_some()
        );
    }

    #[test]
    fn supplied_malformed_reports_fail_before_state_or_scope_skips() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("specs")).unwrap();
        let repo = Repo::new(root.to_path_buf(), None);
        let spec = SpecDir::parse("001-good").unwrap();
        let doc = SpecDoc::from_parts(
            spec.clone(),
            "# 001\n".into(),
            None,
            crate::scenarios::Parsed {
                scenarios: vec![],
                errors: vec![],
            },
        );
        let reports_dir = root.join("reports");
        let acc_dir = reports_dir.join("acceptance");
        std::fs::create_dir_all(&acc_dir).unwrap();

        let approved_absent =
            acceptance_tests(&repo, &spec, &doc, State::Approved, "main", &reports_dir).unwrap();
        assert_eq!(approved_absent.status, Status::Skip);

        std::fs::write(acc_dir.join("junit.xml"), "<not valid xml").unwrap();
        let approved_malformed =
            acceptance_tests(&repo, &spec, &doc, State::Approved, "main", &reports_dir).unwrap();
        assert_eq!(approved_malformed.status, Status::Fail);
        assert_eq!(approved_malformed.metric, "unreadable acceptance JUnit XML");

        std::fs::write(
            acc_dir.join("junit.xml"),
            r#"<testsuites><testsuite name="a"><testcase classname="001-good/ac-1.spec.ts" name="@AC-1"/></testsuite></testsuites>"#,
        )
        .unwrap();
        let approved_valid =
            acceptance_tests(&repo, &spec, &doc, State::Approved, "main", &reports_dir).unwrap();
        assert_eq!(approved_valid.status, Status::Skip);

        let thresholds = Thresholds {
            tiers: [(
                "1".to_owned(),
                crate::rules::TierThresholds {
                    mutation: crate::rules::MutationThreshold {
                        score: 70.0,
                        minimum_mutants: 10,
                    },
                    new_flaky_acceptance_tests: 0,
                    verifiers: 1,
                    verifier_model_family: "any".into(),
                    human_code_read: "always".into(),
                },
            )]
            .into(),
            mutation_scope: vec!["**/domain/**".into()],
            static_analysis: crate::rules::StaticAnalysis { max_errors: 0 },
        };
        let docs_only: ChangedLines = Some([("README.md".to_owned(), [1].into())].into());
        let mut_dir = reports_dir.join("mutation");
        std::fs::create_dir_all(&mut_dir).unwrap();

        std::fs::write(mut_dir.join("report.json"), "{not json").unwrap();
        let mut_malformed = mutation(
            &reports_dir,
            &thresholds,
            Some(1),
            "001-good",
            State::Delivered,
            &docs_only,
        )
        .unwrap();
        assert_eq!(mut_malformed.status, Status::Fail);
        assert_eq!(mut_malformed.metric, "unreadable mutation report");

        std::fs::write(
            mut_dir.join("report.json"),
            r#"{"schemaVersion":"2","files":{}}"#,
        )
        .unwrap();
        let mut_valid_out_of_scope = mutation(
            &reports_dir,
            &thresholds,
            Some(1),
            "001-good",
            State::Delivered,
            &docs_only,
        )
        .unwrap();
        assert_eq!(mut_valid_out_of_scope.status, Status::Skip);
    }

    #[test]
    fn rerun_commands_shell_quote_spec_names_and_use_fixed_temp_prefix() {
        let dir = tempfile::tempdir().unwrap();
        let spec = SpecDir::parse("001-bad$(id)'x").unwrap();
        let rerun = format_acceptance_rerun(&spec, &[], "main", Path::new("reports"));
        assert!(
            rerun.contains("run=$(mktemp -d \"${tmp%/}/aperture-rerun.XXXXXX\")"),
            "{rerun}"
        );
        assert!(
            rerun.contains(
                "aperture dev verify spec '001-bad$(id)'\\''x' --base 'main' --json --reports \"$run\""
            ),
            "{rerun}"
        );
        assert!(!rerun.contains("aperture-rerun-001-bad"), "{rerun}");

        let thresholds = Thresholds {
            tiers: BTreeMap::new(),
            mutation_scope: Vec::new(),
            static_analysis: crate::rules::StaticAnalysis { max_errors: 0 },
        };
        let mut_entry = mutation(
            dir.path(),
            &thresholds,
            None,
            &spec.name,
            State::Delivered,
            &None,
        )
        .unwrap();
        assert!(
            mut_entry
                .rerun
                .contains("aperture dev verify spec '001-bad$(id)'\\''x' --json"),
            "{}",
            mut_entry.rerun
        );
    }

    #[test]
    fn malformed_reports_fail_as_impl_entries_without_claiming_evidence() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();

        let unit_dir = root.join("unit");
        std::fs::create_dir_all(&unit_dir).unwrap();
        let bad_unit = unit_dir.join("broken.xml");
        std::fs::write(&bad_unit, "<testsuite><testcase").unwrap();
        let unit_entry = unit(root, State::Delivered).unwrap();
        assert_eq!(unit_entry.status, Status::Fail);
        assert_eq!(unit_entry.route, Route::Impl);
        assert!(
            unit_entry
                .evidence
                .iter()
                .any(|line| line.contains("broken.xml")),
            "{:?}",
            unit_entry.evidence
        );

        let sarif_dir = root.join("sarif");
        std::fs::create_dir_all(&sarif_dir).unwrap();
        let bad_sarif = sarif_dir.join("broken.sarif");
        std::fs::write(&bad_sarif, "{not json").unwrap();
        let dep_error = Problem {
            level: Level::Error,
            rule: "banned-dependency",
            location: "Cargo.toml".into(),
            message: "banned crate".into(),
        };
        let sarif_entry = static_analysis(root, 0, State::Delivered, &[dep_error]).unwrap();
        assert_eq!(sarif_entry.status, Status::Fail);
        assert_eq!(sarif_entry.route, Route::Impl);
        assert!(
            sarif_entry
                .evidence
                .iter()
                .any(|line| line.contains("banned-dependency")),
            "{:?}",
            sarif_entry.evidence
        );
        assert!(
            sarif_entry
                .evidence
                .iter()
                .any(|line| line.contains("broken.sarif")),
            "{:?}",
            sarif_entry.evidence
        );

        let mutation_dir = root.join("mutation");
        std::fs::create_dir_all(&mutation_dir).unwrap();
        let bad_mutation = mutation_dir.join("broken.json");
        std::fs::write(&bad_mutation, "{not json").unwrap();
        let thresholds = Thresholds {
            tiers: [(
                "1".to_owned(),
                crate::rules::TierThresholds {
                    mutation: crate::rules::MutationThreshold {
                        score: 70.0,
                        minimum_mutants: 10,
                    },
                    new_flaky_acceptance_tests: 0,
                    verifiers: 1,
                    verifier_model_family: "any".into(),
                    human_code_read: "always".into(),
                },
            )]
            .into(),
            mutation_scope: vec!["**/domain/**".into()],
            static_analysis: crate::rules::StaticAnalysis { max_errors: 0 },
        };
        let mut_entry = mutation(
            root,
            &thresholds,
            Some(1),
            "001-good",
            State::Delivered,
            &None,
        )
        .unwrap();
        assert_eq!(mut_entry.status, Status::Fail);
        assert_eq!(mut_entry.route, Route::Impl);
        assert!(mut_entry.survivors.is_empty());
        assert!(
            mut_entry
                .evidence
                .iter()
                .any(|line| line.contains("broken.json")),
            "{:?}",
            mut_entry.evidence
        );

        let acceptance_dir = root.join("acceptance");
        std::fs::create_dir_all(&acceptance_dir).unwrap();
        std::fs::create_dir_all(root.join("specs")).unwrap();
        let bad_acc = acceptance_dir.join("broken.xml");
        std::fs::write(&bad_acc, "<testsuite><testcase").unwrap();
        let repo = Repo::new(root.to_path_buf(), None);
        let good = SpecDir::parse("001-good").unwrap();
        let doc = SpecDoc::from_parts(
            good.clone(),
            "# 001\n".into(),
            None,
            crate::scenarios::Parsed {
                scenarios: Vec::new(),
                errors: Vec::new(),
            },
        );
        let acc_entry =
            acceptance_tests(&repo, &good, &doc, State::Delivered, "main", root).unwrap();
        assert_eq!(acc_entry.status, Status::Fail);
        assert_eq!(acc_entry.route, Route::Impl);
        assert!(acc_entry.scenarios.is_empty());
        assert!(acc_entry.retired.is_empty());
        assert!(
            acc_entry
                .evidence
                .iter()
                .any(|line| line.contains("broken.xml")),
            "{:?}",
            acc_entry.evidence
        );
    }
}
