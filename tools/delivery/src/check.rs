use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use regex::Regex;

use crate::acceptance::{self, TestCase};
use crate::error::{Error, Result};
use crate::finding::Finding;
use crate::lock::{self, Lock};
use crate::markdown;
use crate::repo::{Repo, SpecDir, State};
use crate::rules::ReviewRules;
use crate::scenarios::StepKind;
use crate::spec::SpecDoc;

pub const STRUCTURE: &str = "spec-structure";
pub const GLOSSARY: &str = "glossary";
pub const TRACE: &str = "scenario-trace";
pub const INTEGRITY: &str = "acceptance-integrity";

pub const CHECKS: [&str; 4] = [STRUCTURE, GLOSSARY, TRACE, INTEGRITY];
pub const UNLOCKED_SPECS: [&str; 1] = ["000-boot"];

pub fn requires_lock(spec: &SpecDir, state: State, has_tests: bool, isolated: bool) -> bool {
    if UNLOCKED_SPECS.contains(&spec.name.as_str()) {
        return false;
    }
    state == State::Delivered || (!isolated && has_tests)
}

#[derive(Debug, Clone)]
pub struct SpecReport {
    pub spec: SpecDir,
    pub state: State,
    pub scenarios: usize,
    pub tests: usize,
    pub findings: Vec<Finding>,
}

impl SpecReport {
    pub fn only(mut self, checks: &[String]) -> Self {
        if !checks.is_empty() {
            self.findings
                .retain(|finding| checks.iter().any(|check| check == finding.check));
        }
        self
    }
}

pub struct Checker<'a> {
    pub repo: &'a Repo,
    pub rules: ReviewRules,
    tags: Vec<Regex>,
}

type ScenarioKey = (String, String);

struct DeliveredReplacement {
    retired_file: String,
    locked_tests: Vec<lock::LockedTest>,
}

enum RetirementEdge {
    Active {
        spec: String,
        replacement: String,
        delivered_replacements: Option<Vec<DeliveredReplacement>>,
    },
    WithoutReplacement {
        spec: String,
    },
    MissingLockRetirement {
        spec: String,
    },
    DuplicateLockRetirement {
        spec: String,
    },
}

impl RetirementEdge {
    fn spec(&self) -> &str {
        match self {
            Self::Active { spec, .. }
            | Self::WithoutReplacement { spec }
            | Self::MissingLockRetirement { spec }
            | Self::DuplicateLockRetirement { spec } => spec,
        }
    }
}

type RetirementGraph = BTreeMap<ScenarioKey, Vec<RetirementEdge>>;

struct RetirementLink<'a> {
    check: &'static str,
    location: &'a str,
    source_spec: &'a SpecDir,
    target_spec: &'a SpecDir,
    target_tag: &'a str,
    replacement_tag: &'a str,
    replacement_file: Option<&'a str>,
}

impl<'a> Checker<'a> {
    pub fn new(repo: &'a Repo) -> Result<Self> {
        let rules_text = crate::error::read(&repo.tooling.join(crate::rules::REVIEW_RULES))?;
        let glossary_text = crate::error::read(&repo.path("docs/glossary.md"))?;
        Self::from_sources(repo, &rules_text, &glossary_text)
    }

    pub fn from_sources(repo: &'a Repo, rules_text: &str, glossary_text: &str) -> Result<Self> {
        let rules_path = repo.tooling.join(crate::rules::REVIEW_RULES);
        let rules: ReviewRules = crate::yaml::parse(rules_text)
            .map_err(|error| Error::new(format!("{}: {error}", rules_path.display())))?;
        let glossary = glossary_words(glossary_text);
        for banned in &rules.banned_phrases {
            if !glossary
                .iter()
                .any(|word| word.eq_ignore_ascii_case(&banned.replacement))
            {
                return Err(Error::new(format!(
                    "{}: the banned phrase {:?} points at {:?}, which is not a word in docs/glossary.md",
                    crate::rules::REVIEW_RULES,
                    banned.phrase,
                    banned.replacement
                )));
            }
        }
        let tags = rules
            .scenario_tags
            .iter()
            .map(|pattern| {
                Regex::new(&format!("^(?:{pattern})$")).map_err(|error| {
                    Error::new(format!("bad scenario tag pattern {pattern:?}: {error}"))
                })
            })
            .collect::<Result<_>>()?;
        Ok(Self { repo, rules, tags })
    }

    pub fn check(&self, spec: &SpecDir) -> Result<SpecReport> {
        let doc = SpecDoc::load(self.repo, spec)?;
        let state = self.repo.state(spec);
        let test_files = acceptance::files(self.repo, spec)?;
        let has_tests = !test_files.is_empty();
        let cases = acceptance::cases(self.repo, spec)?;
        let mut findings = self.structure(&doc)?;
        findings.extend(self.glossary(&doc));
        if state != State::Approved || has_tests {
            findings.extend(trace(&doc, &cases));
            findings.extend(self.trace_supersedes(&doc, &cases)?);
        }
        if let Some(lock) = self.lock(spec, state, has_tests, &mut findings) {
            findings.extend(self.integrity(&doc, &lock, &cases)?);
        }
        Ok(SpecReport {
            spec: spec.clone(),
            state,
            scenarios: doc.scenarios.len(),
            tests: cases.len(),
            findings,
        })
    }

    fn lock(
        &self,
        spec: &SpecDir,
        state: State,
        has_tests: bool,
        findings: &mut Vec<Finding>,
    ) -> Option<Lock> {
        match Lock::load(self.repo, spec) {
            Ok(Some(lock)) => Some(lock),
            Ok(None) => {
                if requires_lock(spec, state, has_tests, self.repo.is_isolated()) {
                    let why = if state == State::Delivered {
                        format!("delivered spec {} requires an acceptance.lock", spec.name)
                    } else {
                        format!(
                            "spec {} has acceptance tests without an acceptance.lock; prove them RED and commit the lock",
                            spec.name
                        )
                    };
                    findings.push(
                        Finding::new(INTEGRITY, format!("{} is missing; {why}", spec.lock()))
                            .at(spec.lock()),
                    );
                }
                None
            }
            Err(error) => {
                findings.push(Finding::new(INTEGRITY, error.to_string()).at(spec.lock()));
                None
            }
        }
    }

    pub fn structure(&self, doc: &SpecDoc) -> Result<Vec<Finding>> {
        let mut findings = Vec::new();
        let layout = &self.rules.spec_layout;
        for heading in &layout.spec_headings {
            if !doc.headings.iter().any(|h| h.eq_ignore_ascii_case(heading)) {
                findings.push(
                    Finding::new(STRUCTURE, format!("missing the heading \"## {heading}\""))
                        .at(doc.location(1)),
                );
            }
        }
        match &doc.plan {
            None => findings.push(Finding::new(STRUCTURE, "plan.md is missing").at(doc.dir.plan())),
            Some(plan) => {
                let headings: Vec<String> = markdown::sections(plan)
                    .into_iter()
                    .map(|s| s.title)
                    .collect();
                for heading in &layout.plan_headings {
                    if !headings.iter().any(|h| h.eq_ignore_ascii_case(heading)) {
                        findings.push(
                            Finding::new(
                                STRUCTURE,
                                format!("missing the heading \"## {heading}\""),
                            )
                            .at(format!("{}:1", doc.dir.plan())),
                        );
                    }
                }
            }
        }
        if doc.tier.is_none() {
            findings.push(
                Finding::new(
                    STRUCTURE,
                    "the \"Risk tier\" section names no tier: write \"Tier 1.\" or \"Tier 2.\"",
                )
                .at(doc.location(1)),
            );
        }
        for (line, message) in &doc.parse_errors {
            findings.push(
                Finding::new(STRUCTURE, format!("Gherkin: {message}")).at(doc.location(*line)),
            );
        }
        if doc.scenarios.is_empty() && doc.parse_errors.is_empty() {
            findings.push(Finding::new(STRUCTURE, "the spec has no scenarios").at(doc.location(1)));
        }
        let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
        for scenario in &doc.scenarios {
            let label = scenario.label();
            let at = doc.location(scenario.line);
            match scenario.ac_tags().len() {
                0 => findings.push(
                    Finding::new(
                        STRUCTURE,
                        format!("scenario {:?} has no @AC-n tag", scenario.title),
                    )
                    .at(&at),
                ),
                1 => {}
                _ => findings.push(
                    Finding::new(STRUCTURE, format!("{label} has more than one @AC-n tag")).at(&at),
                ),
            }
            if let Some(tag) = scenario.ac_tag()
                && let Some(first) = seen.insert(tag, scenario.line)
            {
                findings.push(
                    Finding::new(
                        STRUCTURE,
                        format!("{tag} is also used by the scenario at line {first}"),
                    )
                    .at(&at),
                );
            }
            let personas = scenario
                .tags
                .iter()
                .filter(|tag| tag.starts_with("@persona-"))
                .count();
            match personas {
                0 => findings.push(
                    Finding::new(STRUCTURE, format!("{label} has no @persona-* tag")).at(&at),
                ),
                1 => {}
                _ => findings.push(
                    Finding::new(
                        STRUCTURE,
                        format!("{label} has more than one @persona-* tag"),
                    )
                    .at(&at),
                ),
            }
            for tag in &scenario.tags {
                if !self.tags.iter().any(|pattern| pattern.is_match(tag)) {
                    findings.push(
                        Finding::new(
                            STRUCTURE,
                            format!(
                                "{label} carries the tag {tag}, which the glossary does not list"
                            ),
                        )
                        .at(&at),
                    );
                }
            }
            let whens = scenario.count(StepKind::When);
            if whens != 1 {
                findings.push(
                    Finding::new(
                        STRUCTURE,
                        format!("{label} has {whens} When steps; a scenario has exactly one When"),
                    )
                    .at(&at),
                );
            }
            if scenario.count(StepKind::Then) == 0 {
                findings.push(Finding::new(STRUCTURE, format!("{label} has no Then")).at(&at));
            }
            for step in scenario
                .steps
                .iter()
                .filter(|step| step.keyword.eq_ignore_ascii_case("Then"))
            {
                let text = markdown::without_quotes(&step.text);
                if !self
                    .rules
                    .observable
                    .iter()
                    .any(|word| markdown::contains_phrase(&text, word))
                {
                    findings.push(
                        Finding::new(
                            STRUCTURE,
                            format!(
                                "{label}: \"Then {}\" names nothing a person can observe (screen text, an HTTP status, an event, a journal entry, output or an exit status)",
                                step.text
                            ),
                        )
                        .at(doc.location(step.line)),
                    );
                }
            }
        }
        findings.extend(self.supersedes(doc)?);
        Ok(findings)
    }

    pub(crate) fn retired_matches_target(
        repo: &Repo,
        retired: &lock::Retired,
        target: &SpecDir,
        tag: &str,
    ) -> Result<bool> {
        let target_prefix = format!("{}/", target.tests());
        if !retired.file.starts_with(&target_prefix)
            || retired.file.split('/').any(|part| part == "..")
        {
            return Ok(false);
        }
        let path = repo.path(&retired.file);
        if !path.is_file() || lock::sha256(&path)? != retired.sha256 {
            return Ok(false);
        }
        match Lock::load(repo, target) {
            Ok(Some(target_lock)) => Ok(target_lock.tests.iter().any(|locked_test| {
                locked_test.file == retired.file
                    && locked_test.scenario == tag
                    && locked_test.sha256 == retired.sha256
            })),
            Ok(None) if UNLOCKED_SPECS.contains(&target.name.as_str()) => {
                let target_cases =
                    acceptance::cases_in_files(repo, std::slice::from_ref(&retired.file))?;
                Ok(target_cases
                    .iter()
                    .any(|case| case.file == retired.file && case.tags.iter().any(|t| t == tag)))
            }
            Ok(None) | Err(_) => Ok(false),
        }
    }

    fn locked_test_matches_disk(
        repo: &Repo,
        spec: &SpecDir,
        locked_test: &lock::LockedTest,
    ) -> Result<bool> {
        let spec_prefix = format!("{}/", spec.tests());
        if !locked_test.file.starts_with(&spec_prefix)
            || locked_test.file.split('/').any(|part| part == "..")
        {
            return Ok(false);
        }
        let path = repo.path(&locked_test.file);
        if !path.is_file() {
            return Ok(false);
        }
        if lock::sha256(&path)? == locked_test.sha256 {
            return Ok(true);
        }
        Ok(Disputes::load(repo, spec)?.accepted(&locked_test.file))
    }

    fn valid_locked_replacement_file(
        repo: &Repo,
        spec: &SpecDir,
        scenario: &str,
        locked_tests: &[lock::LockedTest],
    ) -> Result<Option<String>> {
        let mut matching_disk = Vec::new();
        for locked in locked_tests {
            if locked.scenario == scenario && Self::locked_test_matches_disk(repo, spec, locked)? {
                matching_disk.push(locked);
            }
        }
        if matching_disk.is_empty() {
            return Ok(None);
        }
        let candidate_files: Vec<String> = matching_disk
            .iter()
            .map(|locked| locked.file.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let cases = acceptance::cases_in_files(repo, &candidate_files)?;
        Ok(matching_disk
            .iter()
            .find(|locked| {
                cases.iter().any(|case| {
                    case.file == locked.file && case.tags.iter().any(|tag| tag == scenario)
                })
            })
            .map(|locked| locked.file.clone()))
    }

    fn retirement_graph(&self, source_state: State) -> Result<RetirementGraph> {
        let mut graph: RetirementGraph = BTreeMap::new();
        let Ok(all) = self.repo.specs() else {
            return Ok(graph);
        };
        for spec_dir in all {
            let state = self.repo.state(&spec_dir);
            if source_state != State::Approved && state != State::Delivered {
                continue;
            }
            let path = self.repo.path(&spec_dir.spec());
            if !path.is_file() {
                continue;
            }
            let text = crate::error::read(&path)?;
            let delivered_lock = if state == State::Delivered {
                Lock::load(self.repo, &spec_dir).ok().flatten()
            } else {
                None
            };
            for entry in crate::spec::supersedes_in(&text) {
                if state != State::Delivered && entry.replaced_by.is_none() {
                    continue;
                }
                let Ok(target) = self.repo.resolve(&entry.spec) else {
                    continue;
                };
                let edge = match entry.replaced_by {
                    None => RetirementEdge::WithoutReplacement {
                        spec: spec_dir.name.clone(),
                    },
                    Some(replaced_by) if state == State::Delivered => {
                        let wanted = format!("{} {}", target.name, entry.tag);
                        let mut retire_count = 0usize;
                        let mut replacements = Vec::new();
                        if let Some(lock) = delivered_lock.as_ref() {
                            for retired in &lock.retires {
                                if self.normalise_key(&retired.scenario) != wanted {
                                    continue;
                                }
                                retire_count += 1;
                                if retire_count > 1 {
                                    continue;
                                }
                                let Some(rep) = retired
                                    .replacement
                                    .as_deref()
                                    .filter(|rep| *rep != retired.file)
                                else {
                                    continue;
                                };
                                let matching: Vec<lock::LockedTest> = lock
                                    .tests
                                    .iter()
                                    .filter(|locked_test| {
                                        locked_test.file == rep
                                            && locked_test.scenario == replaced_by
                                    })
                                    .cloned()
                                    .collect();
                                if !matching.is_empty()
                                    && Self::retired_matches_target(
                                        self.repo, retired, &target, &entry.tag,
                                    )?
                                {
                                    replacements.push(DeliveredReplacement {
                                        retired_file: retired.file.clone(),
                                        locked_tests: matching,
                                    });
                                }
                            }
                        }
                        if retire_count > 1 {
                            RetirementEdge::DuplicateLockRetirement {
                                spec: spec_dir.name.clone(),
                            }
                        } else if !replacements.is_empty() {
                            RetirementEdge::Active {
                                spec: spec_dir.name.clone(),
                                replacement: replaced_by,
                                delivered_replacements: Some(replacements),
                            }
                        } else {
                            RetirementEdge::MissingLockRetirement {
                                spec: spec_dir.name.clone(),
                            }
                        }
                    }
                    Some(replaced_by) => RetirementEdge::Active {
                        spec: spec_dir.name.clone(),
                        replacement: replaced_by,
                        delivered_replacements: None,
                    },
                };
                graph
                    .entry((target.name, entry.tag))
                    .or_default()
                    .push(edge);
            }
        }
        Ok(graph)
    }

    fn check_retirement_chain(
        &self,
        link: &RetirementLink<'_>,
        findings: &mut Vec<Finding>,
    ) -> Result<()> {
        if link.target_spec == link.source_spec {
            findings.push(
                Finding::new(
                    link.check,
                    format!(
                        "spec {} cannot retire its own scenario {}",
                        link.source_spec.name, link.target_tag
                    ),
                )
                .at(link.location),
            );
            return Ok(());
        }
        let graph = self.retirement_graph(self.repo.state(link.source_spec))?;
        let start = (link.target_spec.name.clone(), link.target_tag.to_owned());
        if let Some(start_edges) = graph.get(&start) {
            let competitors: Vec<&str> = start_edges
                .iter()
                .map(RetirementEdge::spec)
                .filter(|spec| *spec != link.source_spec.name)
                .collect();
            let self_claims = start_edges
                .iter()
                .filter(|edge| edge.spec() == link.source_spec.name)
                .count();
            if !competitors.is_empty() || self_claims > 1 {
                let mut claimers: Vec<&str> =
                    start_edges.iter().map(RetirementEdge::spec).collect();
                if self_claims == 0 {
                    claimers.push(&link.source_spec.name);
                }
                findings.push(
                    Finding::new(
                        link.check,
                        format!(
                            "scenario {} {} is superseded by more than one spec: {}",
                            start.0,
                            start.1,
                            claimers.join(", ")
                        ),
                    )
                    .at(link.location),
                );
            }
        }
        let first = (
            link.source_spec.name.clone(),
            link.replacement_tag.to_owned(),
        );
        let mut stack: Vec<(Vec<ScenarioKey>, ScenarioKey, Option<String>)> = vec![(
            vec![start, first.clone()],
            first,
            link.replacement_file.map(str::to_owned),
        )];
        let mut reported_cycle = false;
        let mut reported_ambiguous = BTreeSet::new();
        while let Some((path, current, current_file)) = stack.pop() {
            if let Some(nexts) = graph.get(&current) {
                let is_ambiguous = nexts.len() > 1;
                if is_ambiguous && reported_ambiguous.insert(current.clone()) {
                    let claimers: Vec<&str> = nexts.iter().map(RetirementEdge::spec).collect();
                    findings.push(
                        Finding::new(
                            link.check,
                            format!(
                                "replacement {} {} is superseded by more than one spec: {}",
                                current.0,
                                current.1,
                                claimers.join(", ")
                            ),
                        )
                        .at(link.location),
                    );
                }
                for edge in nexts {
                    let (next_spec, next_tag, next_file) = match edge {
                        RetirementEdge::WithoutReplacement { spec: next_spec } => {
                            findings.push(
                                Finding::new(
                                    link.check,
                                    format!(
                                        "replacement {} {} is itself superseded by {next_spec} without a replacement scenario",
                                        current.0, current.1
                                    ),
                                )
                                .at(link.location),
                            );
                            continue;
                        }
                        RetirementEdge::MissingLockRetirement { spec: next_spec } => {
                            findings.push(
                                Finding::new(
                                    link.check,
                                    format!(
                                        "replacement {} {} is itself superseded by delivered spec {next_spec}, whose acceptance.lock has no matching retirement record for it",
                                        current.0, current.1
                                    ),
                                )
                                .at(link.location),
                            );
                            continue;
                        }
                        RetirementEdge::DuplicateLockRetirement { spec: next_spec } => {
                            findings.push(
                                Finding::new(
                                    link.check,
                                    format!(
                                        "replacement {} {} is itself superseded by delivered spec {next_spec}, whose acceptance.lock retires it more than once",
                                        current.0, current.1
                                    ),
                                )
                                .at(link.location),
                            );
                            continue;
                        }
                        RetirementEdge::Active {
                            spec: next_spec,
                            replacement: next_tag,
                            delivered_replacements,
                        } => {
                            if is_ambiguous {
                                if let Some(replacements) = delivered_replacements
                                    && let Some(expected_file) = current_file.as_deref()
                                    && !replacements
                                        .iter()
                                        .any(|rep| rep.retired_file == expected_file)
                                {
                                    findings.push(
                                        Finding::new(
                                            link.check,
                                            format!(
                                                "replacement {} {} ({expected_file}) is itself superseded by delivered spec {next_spec}, whose acceptance.lock has no matching retirement record for {expected_file}",
                                                current.0, current.1
                                            ),
                                        )
                                        .at(link.location),
                                    );
                                }
                                continue;
                            }
                            let next_file = if let Some(replacements) = delivered_replacements {
                                let matching: Vec<&DeliveredReplacement> =
                                    match current_file.as_deref() {
                                        Some(expected_file) => replacements
                                            .iter()
                                            .filter(|rep| rep.retired_file == expected_file)
                                            .collect(),
                                        None => replacements.iter().collect(),
                                    };
                                if matching.is_empty() {
                                    let expected_file = current_file.as_deref().unwrap_or("");
                                    findings.push(
                                        Finding::new(
                                            link.check,
                                            format!(
                                                "replacement {} {} ({expected_file}) is itself superseded by delivered spec {next_spec}, whose acceptance.lock has no matching retirement record for {expected_file}",
                                                current.0, current.1
                                            ),
                                        )
                                        .at(link.location),
                                    );
                                    continue;
                                }
                                let locked_tests: Vec<lock::LockedTest> = matching
                                    .iter()
                                    .flat_map(|rep| rep.locked_tests.iter().cloned())
                                    .collect();
                                let next_dir = self.repo.resolve(next_spec)?;
                                let Some(valid_file) = Self::valid_locked_replacement_file(
                                    self.repo,
                                    &next_dir,
                                    next_tag,
                                    &locked_tests,
                                )?
                                else {
                                    findings.push(
                                        Finding::new(
                                            link.check,
                                            format!(
                                                "terminal replacement {next_spec} {next_tag} is missing an active locked acceptance test"
                                            ),
                                        )
                                        .at(link.location),
                                    );
                                    continue;
                                };
                                Some(valid_file)
                            } else {
                                None
                            };
                            (next_spec, next_tag, next_file)
                        }
                    };
                    let next = (next_spec.clone(), next_tag.clone());
                    if path.contains(&next) {
                        if !reported_cycle {
                            reported_cycle = true;
                            findings.push(
                                Finding::new(
                                    link.check,
                                    format!(
                                        "circular retirement chain involving {} {} and {} {}",
                                        link.source_spec.name, link.replacement_tag, next.0, next.1
                                    ),
                                )
                                .at(link.location),
                            );
                        }
                        continue;
                    }
                    let mut next_path = path.clone();
                    next_path.push(next.clone());
                    stack.push((next_path, next, next_file));
                }
            } else if current.0 != link.source_spec.name
                && let Ok(term_dir) = self.repo.resolve(&current.0)
            {
                if !self.repo.path(&term_dir.spec()).is_file() {
                    findings.push(
                        Finding::new(
                            link.check,
                            format!(
                                "terminal replacement {} {} has no spec.md",
                                current.0, current.1
                            ),
                        )
                        .at(link.location),
                    );
                } else if self.repo.state(&term_dir) != State::Approved {
                    let has_active_locked = match Lock::load(self.repo, &term_dir)? {
                        Some(lock) => {
                            let candidate_locked: Vec<lock::LockedTest> =
                                match current_file.as_deref() {
                                    Some(expected_file) => lock
                                        .tests
                                        .into_iter()
                                        .filter(|locked| locked.file == expected_file)
                                        .collect(),
                                    None => lock.tests,
                                };
                            Self::valid_locked_replacement_file(
                                self.repo,
                                &term_dir,
                                &current.1,
                                &candidate_locked,
                            )?
                            .is_some()
                        }
                        None => false,
                    };
                    if !has_active_locked {
                        findings.push(
                            Finding::new(
                                link.check,
                                format!(
                                    "terminal replacement {} {} is missing an active locked acceptance test",
                                    current.0, current.1
                                ),
                            )
                            .at(link.location),
                        );
                    }
                }
            }
        }
        Ok(())
    }

    fn supersedes(&self, doc: &SpecDoc) -> Result<Vec<Finding>> {
        let mut findings = Vec::new();
        if let Some(section) = markdown::section(&doc.text, "Supersedes") {
            let parsed_lines: BTreeSet<usize> =
                doc.supersedes.iter().map(|entry| entry.line).collect();
            for item in markdown::list_items(&section.body, section.body_line) {
                if !parsed_lines.contains(&item.line) {
                    findings.push(
                        Finding::new(
                            STRUCTURE,
                            format!(
                                "Supersedes bullet {:?} is malformed; expected \"<spec> @AC-n. ... Replaced by @AC-m.\"",
                                item.text
                            ),
                        )
                        .at(doc.location(item.line)),
                    );
                }
            }
        }
        for entry in &doc.supersedes {
            let at = doc.location(entry.line);
            let Ok(target) = self.repo.resolve(&entry.spec) else {
                findings.push(
                    Finding::new(
                        STRUCTURE,
                        format!(
                            "Supersedes names {}, and no spec {:?} exists",
                            entry.key(),
                            entry.spec
                        ),
                    )
                    .at(at),
                );
                continue;
            };
            if target == doc.dir {
                findings.push(
                    Finding::new(
                        STRUCTURE,
                        format!(
                            "Supersedes names {}, but spec {} cannot supersede its own scenario",
                            entry.key(),
                            doc.dir.name
                        ),
                    )
                    .at(&at),
                );
            }
            let target_doc = SpecDoc::load(self.repo, &target)?;
            if target_doc.scenario(&entry.tag).is_none() {
                findings.push(
                    Finding::new(
                        STRUCTURE,
                        format!(
                            "Supersedes names {}, and {} has no such scenario",
                            entry.key(),
                            target.name
                        ),
                    )
                    .at(&at),
                );
            }
            match &entry.replaced_by {
                None => findings.push(
                    Finding::new(
                        STRUCTURE,
                        format!(
                            "Supersedes lists {} without a replacement scenario (\"Replaced by @AC-n\")",
                            entry.key()
                        ),
                    )
                    .at(&at),
                ),
                Some(replacement) if doc.scenario(replacement).is_none() => findings.push(
                    Finding::new(
                        STRUCTURE,
                        format!(
                            "Supersedes says {} is replaced by {replacement}, which is not a scenario here",
                            entry.key()
                        ),
                    )
                    .at(&at),
                ),
                Some(replacement) => {
                    if target != doc.dir {
                        self.check_retirement_chain(
                            &RetirementLink {
                                check: STRUCTURE,
                                location: &at,
                                source_spec: &doc.dir,
                                target_spec: &target,
                                target_tag: &entry.tag,
                                replacement_tag: replacement,
                                replacement_file: None,
                            },
                            &mut findings,
                        )?;
                    }
                }
            }
        }
        Ok(findings)
    }

    pub fn trace_supersedes(&self, doc: &SpecDoc, cases: &[TestCase]) -> Result<Vec<Finding>> {
        let mut findings = Vec::new();
        for entry in &doc.supersedes {
            let at = doc.location(entry.line);
            let resolved_target = match self.repo.resolve(&entry.spec) {
                Err(_) => {
                    findings.push(
                        Finding::new(
                            TRACE,
                            format!(
                                "Supersedes names {}, and no spec {:?} exists",
                                entry.key(),
                                entry.spec
                            ),
                        )
                        .at(&at),
                    );
                    None
                }
                Ok(target) => {
                    if target == doc.dir {
                        findings.push(
                            Finding::new(
                                TRACE,
                                format!(
                                    "Supersedes names {}, but spec {} cannot retire its own scenario",
                                    entry.key(),
                                    doc.dir.name
                                ),
                            )
                            .at(&at),
                        );
                    }
                    if !self.repo.path(&target.spec()).is_file() {
                        findings.push(
                            Finding::new(
                                TRACE,
                                format!(
                                    "Supersedes names {}, and {} is missing",
                                    entry.key(),
                                    target.spec()
                                ),
                            )
                            .at(&at),
                        );
                    } else {
                        let target_doc = SpecDoc::load(self.repo, &target)?;
                        if target_doc.scenario(&entry.tag).is_none() {
                            findings.push(
                                Finding::new(
                                    TRACE,
                                    format!(
                                        "Supersedes names {}, and {} has no such scenario",
                                        entry.key(),
                                        target.name
                                    ),
                                )
                                .at(&at),
                            );
                        }
                    }
                    Some(target)
                }
            };
            match &entry.replaced_by {
                None => findings.push(
                    Finding::new(
                        TRACE,
                        format!(
                            "Supersedes lists {} without a replacement scenario (\"Replaced by @AC-n\")",
                            entry.key()
                        ),
                    )
                    .at(&at),
                ),
                Some(replacement) => {
                    let has_scenario = doc.scenario(replacement).is_some();
                    let has_test = cases
                        .iter()
                        .any(|case| case.tags.iter().any(|tag| tag == replacement));
                    if !has_scenario || !has_test {
                        findings.push(
                            Finding::new(
                                TRACE,
                                format!(
                                    "Supersedes says {} is replaced by {replacement}, which has no scenario and acceptance test here",
                                    entry.key()
                                ),
                            )
                            .at(&at),
                        );
                    } else if let Some(target) = &resolved_target
                        && target != &doc.dir
                    {
                        self.check_retirement_chain(
                            &RetirementLink {
                                check: TRACE,
                                location: &at,
                                source_spec: &doc.dir,
                                target_spec: target,
                                target_tag: &entry.tag,
                                replacement_tag: replacement,
                                replacement_file: None,
                            },
                            &mut findings,
                        )?;
                    }
                }
            }
        }
        Ok(findings)
    }

    pub fn glossary(&self, doc: &SpecDoc) -> Vec<Finding> {
        let mut findings = Vec::new();
        for scenario in &doc.scenarios {
            let mut texts = vec![(scenario.line, scenario.title.clone())];
            texts.extend(
                scenario
                    .steps
                    .iter()
                    .map(|step| (step.line, step.text.clone())),
            );
            for (line, text) in texts {
                let text = markdown::without_quotes(&text);
                for banned in &self.rules.banned_phrases {
                    if markdown::contains_phrase(&text, &banned.phrase) {
                        findings.push(
                            Finding::new(
                                GLOSSARY,
                                format!(
                                    "{}: {:?} is not the glossary word; {} (docs/glossary.md)",
                                    scenario.label(),
                                    banned.phrase,
                                    glossary_guidance(&banned.phrase, &banned.replacement)
                                ),
                            )
                            .at(doc.location(line)),
                        );
                    }
                }
            }
        }
        findings
    }

    pub fn integrity(
        &self,
        doc: &SpecDoc,
        lock: &Lock,
        cases: &[TestCase],
    ) -> Result<Vec<Finding>> {
        let mut findings = Vec::new();
        let spec = &doc.dir;
        let disputes = Disputes::load(self.repo, spec)?;
        let locked: BTreeSet<&str> = lock.tests.iter().map(|test| test.file.as_str()).collect();
        for test in &lock.tests {
            let path = self.repo.path(&test.file);
            if !path.is_file() {
                findings.push(
                    Finding::new(
                        INTEGRITY,
                        format!("{} is in acceptance.lock but missing", test.file),
                    )
                    .at(spec.lock()),
                );
                continue;
            }
            if lock::sha256(&path)? == test.sha256 || disputes.accepted(&test.file) {
                continue;
            }
            let reason = if disputes.mentions(&test.file) {
                format!("its entry in {} is not marked accepted", spec.disputes())
            } else {
                format!("{} has no accepted entry for it", spec.disputes())
            };
            findings.push(
                Finding::new(
                    INTEGRITY,
                    format!(
                        "{} differs from its hash in acceptance.lock, and {reason}",
                        test.file
                    ),
                )
                .at(&test.file),
            );
        }
        let files: BTreeSet<&str> = cases.iter().map(|case| case.file.as_str()).collect();
        for file in files.difference(&locked) {
            findings.push(
                Finding::new(INTEGRITY, format!("{file} is not in acceptance.lock")).at(*file),
            );
        }
        let harness = lock::harness(self.repo)?;
        let names: BTreeSet<&String> = harness.keys().chain(lock.harness.keys()).collect();
        for name in names {
            if harness.get(name) != lock.harness.get(name) {
                findings.push(
                    Finding::new(
                        INTEGRITY,
                        format!(
                            "the harness differs from the hash acceptance.lock records: {name}"
                        ),
                    )
                    .at(spec.lock()),
                );
            }
        }
        let support = lock::support(self.repo, spec)?;
        let names: BTreeSet<&String> = support.keys().chain(lock.support.keys()).collect();
        for name in names {
            if support.get(name) != lock.support.get(name) && !disputes.accepted(name) {
                findings.push(
                    Finding::new(
                        INTEGRITY,
                        format!("{name} differs from the support hash acceptance.lock records"),
                    )
                    .at(name.as_str()),
                );
            }
        }
        let mut seen_retired = BTreeSet::new();
        for retired in &lock.retires {
            let path = self.repo.path(&retired.file);
            let unchanged = path.is_file() && lock::sha256(&path)? == retired.sha256;
            if !unchanged {
                findings.push(
                    Finding::new(
                        INTEGRITY,
                        format!(
                            "the superseded test {} for {} was edited; a superseded test is replaced, not edited",
                            retired.file, retired.scenario
                        ),
                    )
                    .at(&retired.file),
                );
            }
            let retired_key = self.normalise_key(&retired.scenario);
            if !seen_retired.insert(retired_key.clone()) {
                findings.push(
                    Finding::new(
                        INTEGRITY,
                        format!(
                            "acceptance.lock retires {} more than once",
                            retired.scenario
                        ),
                    )
                    .at(spec.lock()),
                );
            }
            let matching_entry = doc
                .supersedes
                .iter()
                .find(|entry| self.normalise(&entry.spec, &entry.tag) == retired_key);
            let Some(entry) = matching_entry else {
                findings.push(
                    Finding::new(
                        INTEGRITY,
                        format!(
                            "acceptance.lock retires {} ({}), which {} does not list under Supersedes",
                            retired.scenario,
                            retired.file,
                            doc.dir.spec()
                        ),
                    )
                    .at(spec.lock()),
                );
                continue;
            };
            let resolved_target = match self.repo.resolve(&entry.spec) {
                Err(_) => {
                    findings.push(
                        Finding::new(
                            INTEGRITY,
                            format!(
                                "acceptance.lock retires {} ({}), and no spec {:?} exists",
                                retired.scenario, retired.file, entry.spec
                            ),
                        )
                        .at(spec.lock()),
                    );
                    None
                }
                Ok(target) => {
                    if target == *spec {
                        findings.push(
                            Finding::new(
                                INTEGRITY,
                                format!(
                                    "acceptance.lock retires {} ({}), but spec {} cannot retire its own scenario",
                                    retired.scenario, retired.file, spec.name
                                ),
                            )
                            .at(spec.lock()),
                        );
                        None
                    } else {
                        if !self.repo.path(&target.spec()).is_file() {
                            findings.push(
                                Finding::new(
                                    INTEGRITY,
                                    format!(
                                        "acceptance.lock retires {} ({}), and {} is missing",
                                        retired.scenario,
                                        retired.file,
                                        target.spec()
                                    ),
                                )
                                .at(spec.lock()),
                            );
                        } else {
                            let target_doc = SpecDoc::load(self.repo, &target)?;
                            if target_doc.scenario(&entry.tag).is_none() {
                                findings.push(
                                Finding::new(
                                    INTEGRITY,
                                    format!(
                                        "acceptance.lock retires {} ({}), and {} has no such scenario",
                                        retired.scenario, retired.file, target.name
                                    ),
                                )
                                .at(spec.lock()),
                            );
                            }
                        }
                        let target_prefix = format!("{}/", target.tests());
                        if !retired.file.starts_with(&target_prefix)
                            || retired.file.split('/').any(|part| part == "..")
                        {
                            findings.push(
                                Finding::new(
                                    INTEGRITY,
                                    format!(
                                        "acceptance.lock retires {} using {}, which is outside {}",
                                        retired.scenario,
                                        retired.file,
                                        target.tests()
                                    ),
                                )
                                .at(spec.lock()),
                            );
                        } else {
                            let target_cases = acceptance::cases(self.repo, &target)?;
                            let cites_tag = target_cases.iter().any(|case| {
                                case.file == retired.file
                                    && case.tags.iter().any(|tag| tag == &entry.tag)
                            });
                            if !cites_tag {
                                findings.push(
                                Finding::new(
                                    INTEGRITY,
                                    format!(
                                        "acceptance.lock retires {} using {}, which does not cite {}",
                                        retired.scenario, retired.file, entry.tag
                                    ),
                                )
                                .at(spec.lock()),
                            );
                            }
                            match Lock::load(self.repo, &target)? {
                                Some(target_lock) => {
                                    let matches_locked =
                                        target_lock.tests.iter().any(|locked_test| {
                                            locked_test.file == retired.file
                                                && locked_test.scenario == entry.tag
                                                && locked_test.sha256 == retired.sha256
                                        });
                                    if !matches_locked {
                                        findings.push(
                                        Finding::new(
                                            INTEGRITY,
                                            format!(
                                                "acceptance.lock retires {} ({}), which does not match {}'s locked test entry",
                                                retired.scenario,
                                                retired.file,
                                                target.lock()
                                            ),
                                        )
                                        .at(spec.lock()),
                                    );
                                    }
                                }
                                None if !UNLOCKED_SPECS.contains(&target.name.as_str()) => {
                                    findings.push(
                                    Finding::new(
                                        INTEGRITY,
                                        format!(
                                            "acceptance.lock retires {} ({}), but target spec {} has no acceptance.lock",
                                            retired.scenario, retired.file, target.name
                                        ),
                                    )
                                    .at(spec.lock()),
                                );
                                }
                                None => {}
                            }
                        }
                        Some(target)
                    }
                }
            };
            match &entry.replaced_by {
                None => findings.push(
                    Finding::new(
                        INTEGRITY,
                        format!(
                            "Supersedes lists {} without a replacement scenario (\"Replaced by @AC-n\")",
                            entry.key()
                        ),
                    )
                    .at(spec.lock()),
                ),
                Some(replacement_tag) => {
                    if doc.scenario(replacement_tag).is_none() {
                        findings.push(
                            Finding::new(
                                INTEGRITY,
                                format!(
                                    "Supersedes says {} is replaced by {replacement_tag}, which is not a scenario in {}",
                                    entry.key(),
                                    doc.dir.spec()
                                ),
                            )
                            .at(spec.lock()),
                        );
                    }
                    match &retired.replacement {
                        None => findings.push(
                            Finding::new(
                                INTEGRITY,
                                format!(
                                    "Supersedes says {} is replaced by {replacement_tag}, but acceptance.lock names no replacement file",
                                    entry.key()
                                ),
                            )
                            .at(spec.lock()),
                        ),
                        Some(rep_file) => {
                            let rep_prefix = format!("{}/", spec.tests());
                            let in_spec = rep_file.starts_with(&rep_prefix)
                                && !rep_file.split('/').any(|part| part == "..");
                            let in_lock = lock.tests.iter().any(|locked_test| {
                                locked_test.file == *rep_file
                                    && locked_test.scenario == *replacement_tag
                            });
                            let in_cases = cases.iter().any(|case| {
                                case.file == *rep_file
                                    && case.tags.iter().any(|tag| tag == replacement_tag)
                            });
                            if !in_spec || !in_lock || !in_cases || *rep_file == retired.file {
                                findings.push(
                                    Finding::new(
                                        INTEGRITY,
                                        format!(
                                            "acceptance.lock names replacement {rep_file} for {} ({replacement_tag}), which is not an active locked test for {replacement_tag}",
                                            entry.key()
                                        ),
                                    )
                                    .at(spec.lock()),
                                );
                            } else if let Some(target) = &resolved_target
                                && target != spec
                            {
                                let lock_loc = spec.lock();
                                self.check_retirement_chain(
                                    &RetirementLink {
                                        check: INTEGRITY,
                                        location: &lock_loc,
                                        source_spec: spec,
                                        target_spec: target,
                                        target_tag: &entry.tag,
                                        replacement_tag,
                                        replacement_file: Some(rep_file),
                                    },
                                    &mut findings,
                                )?;
                            }
                        }
                    }
                }
            }
        }
        for entry in &doc.supersedes {
            let wanted = self.normalise(&entry.spec, &entry.tag);
            if !lock
                .retires
                .iter()
                .any(|retired| self.normalise_key(&retired.scenario) == wanted)
            {
                findings.push(
                    Finding::new(
                        INTEGRITY,
                        format!(
                            "Supersedes lists {}, but acceptance.lock retires no test for it",
                            entry.key()
                        ),
                    )
                    .at(spec.lock()),
                );
            }
        }
        Ok(findings)
    }

    fn normalise(&self, spec: &str, tag: &str) -> String {
        let name = self
            .repo
            .resolve(spec)
            .map_or_else(|_| spec.to_owned(), |dir| dir.name);
        format!("{name} {tag}")
    }

    fn normalise_key(&self, key: &str) -> String {
        match key.rsplit_once(' ') {
            Some((spec, tag)) => self.normalise(spec, tag),
            None => key.to_owned(),
        }
    }
}

pub fn trace(doc: &SpecDoc, cases: &[TestCase]) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut by_tag: BTreeMap<&str, Vec<&TestCase>> = BTreeMap::new();
    for case in cases {
        for tag in &case.tags {
            by_tag.entry(tag.as_str()).or_default().push(case);
        }
    }
    for scenario in &doc.scenarios {
        let Some(tag) = scenario.ac_tag() else {
            continue;
        };
        match by_tag.get(tag).map_or(0, Vec::len) {
            0 => findings.push(
                Finding::new(
                    TRACE,
                    format!("{tag} {:?} has no acceptance test", scenario.title),
                )
                .at(doc.location(scenario.line)),
            ),
            1 => {}
            _ => findings.push(
                Finding::new(
                    TRACE,
                    format!(
                        "{tag} is cited by more than one test: {}",
                        by_tag[tag]
                            .iter()
                            .map(|case| case.location())
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                )
                .at(doc.location(scenario.line)),
            ),
        }
    }
    for case in cases {
        match case.tags.as_slice() {
            [] => findings.push(
                Finding::new(
                    TRACE,
                    format!("{}: test {:?} cites no scenario", case.file, case.title),
                )
                .at(case.location()),
            ),
            [tag] => {
                if doc.scenario(tag).is_none() {
                    findings.push(
                        Finding::new(
                            TRACE,
                            format!(
                                "{}: test {:?} cites {tag}, and the spec has no such scenario",
                                case.file, case.title
                            ),
                        )
                        .at(case.location()),
                    );
                }
            }
            _ => findings.push(
                Finding::new(
                    TRACE,
                    format!(
                        "{}: test {:?} cites more than one scenario",
                        case.file, case.title
                    ),
                )
                .at(case.location()),
            ),
        }
    }
    findings
}

fn glossary_guidance(phrase: &str, replacement: &str) -> String {
    if phrase.eq_ignore_ascii_case("tenant") {
        format!(
            "use \"Workspace\" for the unit of data and permissions, or {replacement:?} for the account that owns workspaces"
        )
    } else {
        format!("use {replacement:?}")
    }
}

pub fn glossary_words(glossary: &str) -> Vec<String> {
    glossary
        .lines()
        .filter_map(|line| {
            let cells: Vec<&str> = line
                .trim()
                .strip_prefix('|')?
                .split('|')
                .map(str::trim)
                .collect();
            let word = *cells.first()?;
            (!word.is_empty() && word != "Word" && !word.starts_with('-')).then(|| word.to_owned())
        })
        .collect()
}

static DISPUTE_FILE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"tests/acceptance/[\w./-]+\.spec\.ts").unwrap());
static ACCEPTED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?im)^\W*status\W*:\W*accepted\b").unwrap());

#[derive(Debug, Default)]
pub struct Disputes {
    entries: Vec<(BTreeSet<String>, bool)>,
}

impl Disputes {
    pub fn load(repo: &Repo, spec: &SpecDir) -> Result<Self> {
        let path = repo.path(&spec.disputes());
        if !path.is_file() {
            return Ok(Self::default());
        }
        Ok(Self::parse(&crate::error::read(&path)?))
    }

    pub fn parse(text: &str) -> Self {
        let mut entries = Vec::new();
        for section in markdown::sections(text) {
            let body = format!("{}\n{}", section.title, section.body);
            let files = DISPUTE_FILE
                .find_iter(&body)
                .map(|found| found.as_str().to_owned())
                .collect();
            entries.push((files, ACCEPTED.is_match(&section.body)));
        }
        Self { entries }
    }

    pub fn accepted(&self, file: &str) -> bool {
        self.entries
            .iter()
            .any(|(files, accepted)| *accepted && files.contains(file))
    }

    pub fn mentions(&self, file: &str) -> bool {
        self.entries.iter().any(|(files, _)| files.contains(file))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenarios::{Parsed, Scenario, Step};

    fn scenario(tags: &[&str], line: usize) -> Scenario {
        Scenario {
            title: "x".into(),
            line,
            tags: tags.iter().map(|t| (*t).to_owned()).collect(),
            outline: false,
            examples: 0,
            steps: vec![Step {
                keyword: "When".into(),
                kind: StepKind::When,
                text: "y".into(),
                line: line + 1,
            }],
        }
    }

    fn doc(scenarios: Vec<Scenario>) -> SpecDoc {
        SpecDoc::from_parts(
            SpecDir::parse("005-untested").unwrap(),
            String::new(),
            None,
            Parsed {
                scenarios,
                errors: vec![],
            },
        )
    }

    fn case(file: &str, tags: &[&str]) -> TestCase {
        TestCase {
            file: file.into(),
            title: tags.join(" "),
            line: 1,
            tags: tags.iter().map(|t| (*t).to_owned()).collect(),
        }
    }

    #[test]
    fn a_scenario_without_a_test_is_named() {
        let doc = doc(vec![scenario(&["@AC-1"], 10), scenario(&["@AC-2"], 20)]);
        let findings = trace(&doc, &[case("a.spec.ts", &["@AC-1"])]);
        assert_eq!(findings.len(), 1);
        assert!(findings[0].message.starts_with("@AC-2"), "{}", findings[0]);
        assert!(findings[0].message.contains("no acceptance test"));
    }

    #[test]
    fn a_commented_out_test_does_not_trace_its_scenario() {
        let doc = doc(vec![scenario(&["@AC-1"], 10), scenario(&["@AC-2"], 20)]);
        let block = acceptance::parse(
            "tests/acceptance/005-untested/ac-1.spec.ts",
            "/*\ntest(\"@AC-1 a scenario needs an executable test\", async () => {});\n*/\n",
        );
        let line = acceptance::parse(
            "tests/acceptance/005-untested/ac-2.spec.ts",
            "// test(\"@AC-2 another\", async () => {});\n",
        );
        let cases: Vec<TestCase> = block.into_iter().chain(line).collect();
        assert!(cases.is_empty());
        let findings = trace(&doc, &cases);
        assert_eq!(findings.len(), 2);
        assert!(findings[0].message.starts_with("@AC-1"), "{}", findings[0]);
        assert!(findings[0].message.contains("no acceptance test"));
        assert!(findings[1].message.starts_with("@AC-2"), "{}", findings[1]);
    }

    #[test]
    fn a_test_citing_an_unknown_scenario_is_named_with_its_file() {
        let doc = doc(vec![scenario(&["@AC-1"], 10)]);
        let findings = trace(
            &doc,
            &[case("a.spec.ts", &["@AC-1"]), case("b.spec.ts", &["@AC-9"])],
        );
        assert_eq!(findings.len(), 1);
        assert!(findings[0].message.contains("b.spec.ts"));
        assert!(findings[0].message.contains("@AC-9"));
    }

    #[test]
    fn two_tests_for_one_scenario_and_two_tags_in_one_test_are_refused() {
        let doc = doc(vec![scenario(&["@AC-1"], 10), scenario(&["@AC-2"], 20)]);
        let findings = trace(
            &doc,
            &[
                case("a.spec.ts", &["@AC-1"]),
                case("b.spec.ts", &["@AC-1"]),
                case("c.spec.ts", &["@AC-1", "@AC-2"]),
            ],
        );
        assert!(
            findings
                .iter()
                .any(|f| f.message.contains("more than one test"))
        );
        assert!(
            findings
                .iter()
                .any(|f| f.message.contains("more than one scenario"))
        );
    }

    #[test]
    fn glossary_words_come_from_the_first_column() {
        let words = glossary_words(
            "| Word | Means | Do not say |\n|------|---|---|\n| Workspace | unit | project |\n| Probe run | set | job |\n",
        );
        assert_eq!(words, ["Workspace", "Probe run"]);
    }

    #[test]
    fn a_dispute_is_accepted_only_when_marked() {
        let disputes = Disputes::parse(
            "# Disputes\n\n## `tests/acceptance/014-repaired/ac-1-x.spec.ts`\n\nStatus: accepted\n\n## Another\n\nThe test tests/acceptance/010-tampered/ac-1-x.spec.ts contradicts line 20.\n\nStatus: open\n",
        );
        assert!(disputes.accepted("tests/acceptance/014-repaired/ac-1-x.spec.ts"));
        assert!(!disputes.accepted("tests/acceptance/010-tampered/ac-1-x.spec.ts"));
        assert!(disputes.mentions("tests/acceptance/010-tampered/ac-1-x.spec.ts"));
    }

    #[test]
    fn delivered_specs_other_than_000_boot_require_acceptance_lock() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::create_dir_all(root.join("quality")).unwrap();
        std::fs::write(
            root.join("docs/glossary.md"),
            "| Word | Means |\n|---|---|\n",
        )
        .unwrap();
        std::fs::write(
            root.join("quality/review-rules.yaml"),
            "spec_layout:\n  spec_headings: []\n  plan_headings: []\nscenario_tags: []\nobservable: []\nbanned_phrases: []\nrisk_rules: []\nanti_cheat:\n  code_extensions: [rs]\n  test_paths: []\n  rules: []\n",
        )
        .unwrap();
        for name in [
            "000-boot",
            "001-delivery-tooling",
            "002-sign-in",
            "003-damaged",
        ] {
            std::fs::create_dir_all(root.join("specs").join(name)).unwrap();
        }
        std::fs::write(root.join("specs/000-boot/verification.md"), "pass\n").unwrap();
        std::fs::write(
            root.join("specs/001-delivery-tooling/verification.md"),
            "pass\n",
        )
        .unwrap();
        std::fs::write(root.join("specs/003-damaged/verification.md"), "pass\n").unwrap();
        std::fs::write(root.join("specs/003-damaged/acceptance.lock"), "{bad json").unwrap();

        let repo = Repo::new(root.to_path_buf(), None);
        let checker = Checker::new(&repo).unwrap();

        let boot = SpecDir::parse("000-boot").unwrap();
        let mut findings = Vec::new();
        assert!(
            checker
                .lock(&boot, repo.state(&boot), true, &mut findings)
                .is_none()
        );
        assert!(findings.is_empty(), "{findings:?}");

        let delivery = SpecDir::parse("001-delivery-tooling").unwrap();
        let mut findings = Vec::new();
        assert!(
            checker
                .lock(&delivery, repo.state(&delivery), true, &mut findings)
                .is_none()
        );
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].check, INTEGRITY);
        assert!(findings[0].message.contains("missing"), "{}", findings[0]);

        let approved = SpecDir::parse("002-sign-in").unwrap();
        let mut findings = Vec::new();
        assert!(
            checker
                .lock(&approved, repo.state(&approved), false, &mut findings)
                .is_none()
        );
        assert!(findings.is_empty(), "{findings:?}");

        let mut test_pr_findings = Vec::new();
        assert!(
            checker
                .lock(
                    &approved,
                    repo.state(&approved),
                    true,
                    &mut test_pr_findings
                )
                .is_none()
        );
        assert_eq!(test_pr_findings.len(), 1);
        assert_eq!(test_pr_findings[0].check, INTEGRITY);
        assert!(
            test_pr_findings[0].message.contains("acceptance tests"),
            "{}",
            test_pr_findings[0]
        );
        assert!(!requires_lock(&approved, State::Approved, true, true));

        let damaged = SpecDir::parse("003-damaged").unwrap();
        let mut findings = Vec::new();
        assert!(
            checker
                .lock(&damaged, repo.state(&damaged), true, &mut findings)
                .is_none()
        );
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].check, INTEGRITY);
        assert!(!findings[0].message.contains("missing"), "{}", findings[0]);
    }

    #[test]
    fn integrity_rejects_undeclared_wrong_file_and_unreplaced_retirements() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::create_dir_all(root.join("quality")).unwrap();
        std::fs::create_dir_all(root.join("specs/001-good")).unwrap();
        std::fs::create_dir_all(root.join("specs/002-new")).unwrap();
        std::fs::create_dir_all(root.join("tests/acceptance/001-good")).unwrap();
        std::fs::create_dir_all(root.join("tests/acceptance/002-new")).unwrap();
        std::fs::write(
            root.join("docs/glossary.md"),
            "| Word | Means |\n|---|---|\n",
        )
        .unwrap();
        std::fs::write(
            root.join("quality/review-rules.yaml"),
            "spec_layout:\n  spec_headings: []\n  plan_headings: []\nscenario_tags: []\nobservable: []\nbanned_phrases: []\nrisk_rules: []\nanti_cheat:\n  code_extensions: [rs]\n  test_paths: []\n  rules: []\n",
        )
        .unwrap();
        let old_file = "tests/acceptance/001-good/ac-1.spec.ts";
        let rep_file = "tests/acceptance/002-new/ac-1.spec.ts";
        std::fs::write(
            root.join(old_file),
            "test(\"@AC-1 old\", async () => {});\n",
        )
        .unwrap();
        std::fs::write(
            root.join(rep_file),
            "test(\"@AC-1 new\", async () => {});\n",
        )
        .unwrap();
        let old_sha = lock::sha256(&root.join(old_file)).unwrap();
        let rep_sha = lock::sha256(&root.join(rep_file)).unwrap();

        let repo = Repo::new(root.to_path_buf(), None);
        let checker = Checker::new(&repo).unwrap();
        let new_spec = SpecDir::parse("002-new").unwrap();
        let base_doc = SpecDoc::from_parts(
            new_spec.clone(),
            "# 002. New\n\n## Supersedes\n\n- `good @AC-1`. Replaced by `@AC-1`.\n".into(),
            None,
            Parsed {
                scenarios: vec![scenario(&["@AC-1"], 1)],
                errors: vec![],
            },
        );
        let new_cases = vec![case(rep_file, &["@AC-1"])];

        let undeclared = Lock {
            version: 1,
            spec: "002-new".into(),
            base: "a".repeat(40),
            runner: "@playwright/test 1.65.2".into(),
            harness: BTreeMap::new(),
            tests: vec![lock::LockedTest {
                file: rep_file.into(),
                scenario: "@AC-1".into(),
                sha256: rep_sha.clone(),
            }],
            retires: vec![
                lock::Retired {
                    scenario: "good @AC-1".into(),
                    file: old_file.into(),
                    sha256: old_sha.clone(),
                    replacement: Some(rep_file.into()),
                },
                lock::Retired {
                    scenario: "good @AC-2".into(),
                    file: old_file.into(),
                    sha256: old_sha.clone(),
                    replacement: None,
                },
            ],
            support: BTreeMap::new(),
        };
        let doc_no_resolve = SpecDoc::from_parts(
            new_spec.clone(),
            "# 002. New\n\n## Supersedes\n\nNone.\n".into(),
            None,
            Parsed {
                scenarios: vec![scenario(&["@AC-1"], 1)],
                errors: vec![],
            },
        );
        let undeclared_findings = checker
            .integrity(&doc_no_resolve, &undeclared, &new_cases)
            .unwrap();
        assert!(
            undeclared_findings
                .iter()
                .any(|f| f.message.contains("does not list under Supersedes")),
            "{undeclared_findings:?}"
        );

        let missing_rep = Lock {
            retires: vec![lock::Retired {
                scenario: "good @AC-1".into(),
                file: "tests/acceptance/002-new/ac-1.spec.ts".into(),
                sha256: rep_sha,
                replacement: None,
            }],
            ..undeclared
        };
        let missing_rep_findings = checker
            .integrity(&base_doc, &missing_rep, &new_cases)
            .unwrap();
        assert!(
            missing_rep_findings
                .iter()
                .any(|f| f.message.contains("outside tests/acceptance/001-good")),
            "{missing_rep_findings:?}"
        );
        assert!(
            missing_rep_findings
                .iter()
                .any(|f| f.message.contains("names no replacement file")),
            "{missing_rep_findings:?}"
        );

        let unresolved_doc = SpecDoc::from_parts(
            new_spec.clone(),
            "# 002. New\n\n## Supersedes\n\n- `absent @AC-7`. Gone.\n".into(),
            None,
            Parsed {
                scenarios: vec![scenario(&["@AC-1"], 1)],
                errors: vec![],
            },
        );
        let unresolved_lock = Lock {
            retires: vec![lock::Retired {
                scenario: "absent @AC-7".into(),
                file: old_file.into(),
                sha256: old_sha,
                replacement: None,
            }],
            ..missing_rep
        };
        let unresolved_integrity = checker
            .integrity(&unresolved_doc, &unresolved_lock, &new_cases)
            .unwrap();
        assert!(
            unresolved_integrity
                .iter()
                .any(|f| f.message.contains("no spec \"absent\" exists")),
            "{unresolved_integrity:?}"
        );
        assert!(
            unresolved_integrity
                .iter()
                .any(|f| f.message.contains("without a replacement scenario")),
            "{unresolved_integrity:?}"
        );
        let unresolved_trace = checker
            .trace_supersedes(&unresolved_doc, &new_cases)
            .unwrap();
        assert!(
            unresolved_trace
                .iter()
                .any(|f| f.check == TRACE && f.message.contains("no spec \"absent\" exists")),
            "{unresolved_trace:?}"
        );
        assert!(
            unresolved_trace
                .iter()
                .any(|f| f.check == TRACE && f.message.contains("without a replacement scenario")),
            "{unresolved_trace:?}"
        );

        let self_doc = SpecDoc::from_parts(
            new_spec.clone(),
            "# 002. New\n\n## Supersedes\n\n- `new @AC-1`. Replaced by `@AC-1`.\n".into(),
            None,
            Parsed {
                scenarios: vec![scenario(&["@AC-1"], 1)],
                errors: vec![],
            },
        );
        let self_lock = Lock {
            retires: vec![lock::Retired {
                scenario: "new @AC-1".into(),
                file: rep_file.into(),
                sha256: lock::sha256(&root.join(rep_file)).unwrap(),
                replacement: Some(rep_file.into()),
            }],
            ..unresolved_lock.clone()
        };
        assert!(
            checker
                .trace_supersedes(&self_doc, &new_cases)
                .unwrap()
                .iter()
                .any(|f| f.check == TRACE && f.message.contains("cannot retire its own")),
            "expected self-retirement trace finding"
        );
        assert!(
            checker
                .integrity(&self_doc, &self_lock, &new_cases)
                .unwrap()
                .iter()
                .any(|f| f.check == INTEGRITY && f.message.contains("cannot retire its own")),
            "expected self-retirement integrity finding"
        );

        std::fs::write(
            root.join("specs/001-good/spec.md"),
            "# 001. Good\n\n## Supersedes\n\n- `new @AC-1`. Replaced by `@AC-1`.\n",
        )
        .unwrap();
        std::fs::write(
            root.join("specs/002-new/spec.md"),
            "# 002. New\n\n## Supersedes\n\n- `good @AC-1`. Replaced by `@AC-1`.\n",
        )
        .unwrap();
        let good_spec = SpecDir::parse("001-good").unwrap();
        let mut cycle_trace = Vec::new();
        let trace_loc = base_doc.location(1);
        checker
            .check_retirement_chain(
                &RetirementLink {
                    check: TRACE,
                    location: &trace_loc,
                    source_spec: &new_spec,
                    target_spec: &good_spec,
                    target_tag: "@AC-1",
                    replacement_tag: "@AC-1",
                    replacement_file: None,
                },
                &mut cycle_trace,
            )
            .unwrap();
        assert!(
            cycle_trace
                .iter()
                .any(|f| f.check == TRACE && f.message.contains("circular retirement chain")),
            "{cycle_trace:?}"
        );
        let mut cycle_integrity = Vec::new();
        let lock_loc = new_spec.lock();
        checker
            .check_retirement_chain(
                &RetirementLink {
                    check: INTEGRITY,
                    location: &lock_loc,
                    source_spec: &new_spec,
                    target_spec: &good_spec,
                    target_tag: "@AC-1",
                    replacement_tag: "@AC-1",
                    replacement_file: None,
                },
                &mut cycle_integrity,
            )
            .unwrap();
        assert!(
            cycle_integrity
                .iter()
                .any(|f| f.check == INTEGRITY && f.message.contains("circular retirement chain")),
            "{cycle_integrity:?}"
        );
    }

    #[test]
    fn tenant_glossary_diagnostic_distinguishes_workspace_from_organization() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::create_dir_all(root.join("quality")).unwrap();
        std::fs::write(
            root.join("docs/glossary.md"),
            "| Word | Means |\n|---|---|\n| Organization | owns workspaces |\n| Workspace | unit of data and permissions |\n| Probe | one prompt |\n",
        )
        .unwrap();
        std::fs::write(
            root.join("quality/review-rules.yaml"),
            "spec_layout:\n  spec_headings: []\n  plan_headings: []\nscenario_tags: []\nobservable: []\nbanned_phrases:\n  - phrase: tenant\n    use: Organization\n  - phrase: LLM call\n    use: Probe\nrisk_rules: []\nanti_cheat:\n  code_extensions: [rs]\n  test_paths: []\n  rules: []\n",
        )
        .unwrap();
        let repo = Repo::new(root.to_path_buf(), None);
        let checker = Checker::new(&repo).unwrap();
        let spec_dir = SpecDir::parse("004-banned-word").unwrap();

        let make_doc = |title: &str, step_text: &str| {
            SpecDoc::from_parts(
                spec_dir.clone(),
                String::new(),
                None,
                Parsed {
                    scenarios: vec![Scenario {
                        title: title.into(),
                        line: 10,
                        tags: vec!["@AC-1".into()],
                        outline: false,
                        examples: 0,
                        steps: vec![Step {
                            keyword: "Given".into(),
                            kind: StepKind::Given,
                            text: step_text.into(),
                            line: 11,
                        }],
                    }],
                    errors: vec![],
                },
            )
        };

        for (title, step_text) in [
            (
                "Workspace context",
                "a tenant \"acme\" that holds one brand",
            ),
            ("Organization context", "a tenant that owns two workspaces"),
            ("Greeting a tenant", "a clean checkout"),
        ] {
            let findings = checker.glossary(&make_doc(title, step_text));
            assert_eq!(findings.len(), 1, "{title}: {findings:?}");
            let msg = &findings[0].message;
            assert!(msg.contains("\"tenant\""), "{msg}");
            assert!(
                msg.contains("use \"Workspace\" for the unit of data and permissions, or \"Organization\" for the account that owns workspaces"),
                "{msg}"
            );
            assert!(
                !msg.contains("; use \"Organization\" (docs/glossary.md)"),
                "{msg}"
            );
        }

        let probe_findings = checker.glossary(&make_doc("Other phrase", "an LLM call is sent"));
        assert_eq!(probe_findings.len(), 1, "{probe_findings:?}");
        assert!(
            probe_findings[0].message.contains(
                "\"LLM call\" is not the glossary word; use \"Probe\" (docs/glossary.md)"
            ),
            "{}",
            probe_findings[0].message
        );
    }

    #[test]
    fn integrity_flags_support_file_added_to_empty_support_lock() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::create_dir_all(root.join("quality")).unwrap();
        std::fs::create_dir_all(root.join("specs/001-good")).unwrap();
        std::fs::create_dir_all(root.join("tests/acceptance/001-good")).unwrap();
        std::fs::write(
            root.join("docs/glossary.md"),
            "| Word | Means |\n|---|---|\n",
        )
        .unwrap();
        std::fs::write(
            root.join("quality/review-rules.yaml"),
            "spec_layout:\n  spec_headings: []\n  plan_headings: []\nscenario_tags: []\nobservable: []\nbanned_phrases: []\nrisk_rules: []\nanti_cheat:\n  code_extensions: [rs]\n  test_paths: []\n  rules: []\n",
        )
        .unwrap();
        let test_file = "tests/acceptance/001-good/ac-1.spec.ts";
        std::fs::write(root.join(test_file), "test(\"@AC-1 x\", async () => {});\n").unwrap();
        std::fs::write(
            root.join("tests/acceptance/001-good/helper.ts"),
            "export const x = 1;\n",
        )
        .unwrap();
        let sha = lock::sha256(&root.join(test_file)).unwrap();
        let repo = Repo::new(root.to_path_buf(), None);
        let checker = Checker::new(&repo).unwrap();
        let spec_dir = SpecDir::parse("001-good").unwrap();
        let spec_doc = SpecDoc::from_parts(
            spec_dir,
            "# 001. Good\n".into(),
            None,
            Parsed {
                scenarios: vec![scenario(&["@AC-1"], 1)],
                errors: vec![],
            },
        );
        let empty_support_lock = Lock {
            version: 1,
            spec: "001-good".into(),
            base: "a".repeat(40),
            runner: "@playwright/test 1.65.2".into(),
            harness: BTreeMap::new(),
            tests: vec![lock::LockedTest {
                file: test_file.into(),
                scenario: "@AC-1".into(),
                sha256: sha,
            }],
            retires: vec![],
            support: BTreeMap::new(),
        };
        let findings = checker
            .integrity(
                &spec_doc,
                &empty_support_lock,
                &[case(test_file, &["@AC-1"])],
            )
            .unwrap();
        assert!(
            findings
                .iter()
                .any(|f| f.check == INTEGRITY && f.message.contains("helper.ts")),
            "{findings:?}"
        );
    }

    #[test]
    fn draft_supersedes_does_not_break_delivered_retirement_chain() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::create_dir_all(root.join("quality")).unwrap();
        std::fs::create_dir_all(root.join("specs/001-good")).unwrap();
        std::fs::create_dir_all(root.join("specs/002-superseder")).unwrap();
        std::fs::create_dir_all(root.join("specs/003-draft")).unwrap();
        std::fs::write(
            root.join("docs/glossary.md"),
            "| Word | Means |\n|---|---|\n",
        )
        .unwrap();
        std::fs::write(
            root.join("quality/review-rules.yaml"),
            "spec_layout:\n  spec_headings: []\n  plan_headings: []\nscenario_tags: []\nobservable: []\nbanned_phrases: []\nrisk_rules: []\nanti_cheat:\n  code_extensions: [rs]\n  test_paths: []\n  rules: []\n",
        )
        .unwrap();
        std::fs::write(root.join("specs/001-good/spec.md"), "# 001\n").unwrap();
        std::fs::write(root.join("specs/001-good/verification.md"), "pass\n").unwrap();
        std::fs::write(
            root.join("specs/002-superseder/spec.md"),
            "# 002\n\n## Supersedes\n\n- `good @AC-1`. Replaced by `@AC-1`.\n",
        )
        .unwrap();
        std::fs::write(root.join("specs/002-superseder/verification.md"), "pass\n").unwrap();
        std::fs::write(
            root.join("specs/003-draft/spec.md"),
            "# 003\n\n## Supersedes\n\n- `superseder @AC-1`. Draft without replacement yet.\n",
        )
        .unwrap();

        let repo = Repo::new(root.to_path_buf(), None);
        let checker = Checker::new(&repo).unwrap();
        let good = SpecDir::parse("001-good").unwrap();
        let superseder = SpecDir::parse("002-superseder").unwrap();
        let mut findings = Vec::new();
        checker
            .check_retirement_chain(
                &RetirementLink {
                    check: INTEGRITY,
                    location: "specs/002-superseder/acceptance.lock",
                    source_spec: &superseder,
                    target_spec: &good,
                    target_tag: "@AC-1",
                    replacement_tag: "@AC-1",
                    replacement_file: None,
                },
                &mut findings,
            )
            .unwrap();
        assert!(findings.is_empty(), "{findings:?}");
    }

    #[test]
    fn delivered_supersedes_requires_matching_lock_retirement_record() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::create_dir_all(root.join("quality")).unwrap();
        std::fs::create_dir_all(root.join("specs/001-a")).unwrap();
        std::fs::create_dir_all(root.join("specs/002-b")).unwrap();
        std::fs::create_dir_all(root.join("specs/003-c")).unwrap();
        std::fs::create_dir_all(root.join("tests/acceptance/001-a")).unwrap();
        std::fs::create_dir_all(root.join("tests/acceptance/002-b")).unwrap();
        std::fs::create_dir_all(root.join("tests/acceptance/003-c")).unwrap();
        std::fs::write(
            root.join("docs/glossary.md"),
            "| Word | Means |\n|---|---|\n",
        )
        .unwrap();
        std::fs::write(
            root.join("quality/review-rules.yaml"),
            "spec_layout:\n  spec_headings: []\n  plan_headings: []\nscenario_tags: []\nobservable: []\nbanned_phrases: []\nrisk_rules: []\nanti_cheat:\n  code_extensions: [rs]\n  test_paths: []\n  rules: []\n",
        )
        .unwrap();
        std::fs::write(root.join("specs/001-a/spec.md"), "# 001\n").unwrap();
        std::fs::write(root.join("specs/001-a/verification.md"), "pass\n").unwrap();
        std::fs::write(
            root.join("specs/002-b/spec.md"),
            "# 002\n\n## Supersedes\n\n- `a @AC-1`. Replaced by `@AC-1`.\n",
        )
        .unwrap();
        std::fs::write(root.join("specs/002-b/verification.md"), "pass\n").unwrap();
        std::fs::write(
            root.join("specs/003-c/spec.md"),
            "# 003\n\n## Supersedes\n\n- `b @AC-1`. Replaced by `@AC-1`.\n",
        )
        .unwrap();
        std::fs::write(root.join("specs/003-c/verification.md"), "pass\n").unwrap();

        let a_file = "tests/acceptance/001-a/ac-1.spec.ts";
        let b_file = "tests/acceptance/002-b/ac-1.spec.ts";
        let c_file = "tests/acceptance/003-c/ac-1.spec.ts";
        std::fs::write(root.join(a_file), "test(\"@AC-1 a\", async () => {});\n").unwrap();
        std::fs::write(root.join(b_file), "test(\"@AC-1 b\", async () => {});\n").unwrap();
        std::fs::write(root.join(c_file), "test(\"@AC-1 c\", async () => {});\n").unwrap();
        let a_sha = lock::sha256(&root.join(a_file)).unwrap();
        let b_sha = lock::sha256(&root.join(b_file)).unwrap();
        let c_sha = lock::sha256(&root.join(c_file)).unwrap();

        let b_lock = Lock {
            version: 1,
            spec: "002-b".into(),
            base: "a".repeat(40),
            runner: "@playwright/test 1.65.2".into(),
            harness: BTreeMap::new(),
            tests: vec![lock::LockedTest {
                file: b_file.into(),
                scenario: "@AC-1".into(),
                sha256: b_sha.clone(),
            }],
            retires: vec![],
            support: BTreeMap::new(),
        };
        std::fs::write(
            root.join("specs/002-b/acceptance.lock"),
            serde_json::to_string_pretty(&b_lock).unwrap(),
        )
        .unwrap();

        let c_lock_missing_retire = Lock {
            version: 1,
            spec: "003-c".into(),
            base: "a".repeat(40),
            runner: "@playwright/test 1.65.2".into(),
            harness: BTreeMap::new(),
            tests: vec![lock::LockedTest {
                file: c_file.into(),
                scenario: "@AC-1".into(),
                sha256: c_sha.clone(),
            }],
            retires: vec![],
            support: BTreeMap::new(),
        };
        std::fs::write(
            root.join("specs/003-c/acceptance.lock"),
            serde_json::to_string_pretty(&c_lock_missing_retire).unwrap(),
        )
        .unwrap();

        let repo = Repo::new(root.to_path_buf(), None);
        let checker = Checker::new(&repo).unwrap();
        let a_spec = SpecDir::parse("001-a").unwrap();
        let b_spec = SpecDir::parse("002-b").unwrap();

        let missing_graph = checker.retirement_graph(State::Delivered).unwrap();
        let missing_edges = missing_graph
            .get(&("002-b".to_owned(), "@AC-1".to_owned()))
            .unwrap();
        assert_eq!(missing_edges.len(), 1);
        assert!(matches!(
            &missing_edges[0],
            RetirementEdge::MissingLockRetirement { spec } if spec == "003-c"
        ));

        let mut missing_findings = Vec::new();
        checker
            .check_retirement_chain(
                &RetirementLink {
                    check: INTEGRITY,
                    location: "specs/002-b/acceptance.lock",
                    source_spec: &b_spec,
                    target_spec: &a_spec,
                    target_tag: "@AC-1",
                    replacement_tag: "@AC-1",
                    replacement_file: None,
                },
                &mut missing_findings,
            )
            .unwrap();
        assert!(
            missing_findings
                .iter()
                .any(|f| f.message.contains("no matching retirement record")),
            "{missing_findings:?}"
        );

        let c_lock_wrong_file = Lock {
            retires: vec![lock::Retired {
                scenario: "b @AC-1".into(),
                file: a_file.into(),
                sha256: a_sha,
                replacement: Some(c_file.into()),
            }],
            ..c_lock_missing_retire.clone()
        };
        std::fs::write(
            root.join("specs/003-c/acceptance.lock"),
            serde_json::to_string_pretty(&c_lock_wrong_file).unwrap(),
        )
        .unwrap();

        let wrong_file_graph = checker.retirement_graph(State::Delivered).unwrap();
        let wrong_file_edges = wrong_file_graph
            .get(&("002-b".to_owned(), "@AC-1".to_owned()))
            .unwrap();
        assert_eq!(wrong_file_edges.len(), 1);
        assert!(matches!(
            &wrong_file_edges[0],
            RetirementEdge::MissingLockRetirement { spec } if spec == "003-c"
        ));

        let mut wrong_file_findings = Vec::new();
        checker
            .check_retirement_chain(
                &RetirementLink {
                    check: INTEGRITY,
                    location: "specs/002-b/acceptance.lock",
                    source_spec: &b_spec,
                    target_spec: &a_spec,
                    target_tag: "@AC-1",
                    replacement_tag: "@AC-1",
                    replacement_file: None,
                },
                &mut wrong_file_findings,
            )
            .unwrap();
        assert!(
            wrong_file_findings
                .iter()
                .any(|f| f.message.contains("no matching retirement record")),
            "{wrong_file_findings:?}"
        );

        let c_lock_wrong_sha = Lock {
            retires: vec![lock::Retired {
                scenario: "b @AC-1".into(),
                file: b_file.into(),
                sha256: "0".repeat(64),
                replacement: Some(c_file.into()),
            }],
            ..c_lock_missing_retire.clone()
        };
        std::fs::write(
            root.join("specs/003-c/acceptance.lock"),
            serde_json::to_string_pretty(&c_lock_wrong_sha).unwrap(),
        )
        .unwrap();

        let wrong_sha_graph = checker.retirement_graph(State::Delivered).unwrap();
        let wrong_sha_edges = wrong_sha_graph
            .get(&("002-b".to_owned(), "@AC-1".to_owned()))
            .unwrap();
        assert_eq!(wrong_sha_edges.len(), 1);
        assert!(matches!(
            &wrong_sha_edges[0],
            RetirementEdge::MissingLockRetirement { spec } if spec == "003-c"
        ));

        let c_lock_with_retire = Lock {
            retires: vec![lock::Retired {
                scenario: "b @AC-1".into(),
                file: b_file.into(),
                sha256: b_sha.clone(),
                replacement: Some(c_file.into()),
            }],
            ..c_lock_missing_retire
        };
        std::fs::write(
            root.join("specs/003-c/acceptance.lock"),
            serde_json::to_string_pretty(&c_lock_with_retire).unwrap(),
        )
        .unwrap();

        let valid_graph = checker.retirement_graph(State::Delivered).unwrap();
        let valid_edges = valid_graph
            .get(&("002-b".to_owned(), "@AC-1".to_owned()))
            .unwrap();
        assert_eq!(valid_edges.len(), 1);
        assert!(matches!(
            &valid_edges[0],
            RetirementEdge::Active { spec, replacement, .. }
                if spec == "003-c" && replacement == "@AC-1"
        ));

        for duplicate_second in [
            lock::Retired {
                scenario: "002-b @AC-1".into(),
                file: b_file.into(),
                sha256: b_sha,
                replacement: Some(c_file.into()),
            },
            lock::Retired {
                scenario: "002-b @AC-1".into(),
                file: b_file.into(),
                sha256: "0".repeat(64),
                replacement: None,
            },
        ] {
            let mut dup_lock = c_lock_with_retire.clone();
            dup_lock.retires.push(duplicate_second);
            std::fs::write(
                root.join("specs/003-c/acceptance.lock"),
                serde_json::to_string_pretty(&dup_lock).unwrap(),
            )
            .unwrap();

            let dup_graph = checker.retirement_graph(State::Delivered).unwrap();
            let dup_edges = dup_graph
                .get(&("002-b".to_owned(), "@AC-1".to_owned()))
                .unwrap();
            assert_eq!(dup_edges.len(), 1);
            assert!(matches!(
                &dup_edges[0],
                RetirementEdge::DuplicateLockRetirement { spec } if spec == "003-c"
            ));

            let mut dup_findings = Vec::new();
            checker
                .check_retirement_chain(
                    &RetirementLink {
                        check: INTEGRITY,
                        location: "specs/002-b/acceptance.lock",
                        source_spec: &b_spec,
                        target_spec: &a_spec,
                        target_tag: "@AC-1",
                        replacement_tag: "@AC-1",
                        replacement_file: Some(b_file),
                    },
                    &mut dup_findings,
                )
                .unwrap();
            assert!(
                dup_findings
                    .iter()
                    .any(|f| f.message.contains("retires it more than once")),
                "{dup_findings:?}"
            );
        }
    }

    #[test]
    fn competing_retirement_claims_are_rejected_at_start_and_continuation() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::create_dir_all(root.join("quality")).unwrap();
        for name in ["001-a", "002-b", "003-c", "004-draft", "005-e"] {
            std::fs::create_dir_all(root.join("specs").join(name)).unwrap();
        }
        std::fs::write(
            root.join("docs/glossary.md"),
            "| Word | Means |\n|---|---|\n",
        )
        .unwrap();
        std::fs::write(
            root.join("quality/review-rules.yaml"),
            "spec_layout:\n  spec_headings: []\n  plan_headings: []\nscenario_tags: []\nobservable: []\nbanned_phrases: []\nrisk_rules: []\nanti_cheat:\n  code_extensions: [rs]\n  test_paths: []\n  rules: []\n",
        )
        .unwrap();
        std::fs::write(root.join("specs/001-a/spec.md"), "# 001\n").unwrap();
        std::fs::write(root.join("specs/001-a/verification.md"), "pass\n").unwrap();
        std::fs::write(
            root.join("specs/002-b/spec.md"),
            "# 002\n\n## Supersedes\n\n- `a @AC-1`. Replaced by `@AC-1`.\n",
        )
        .unwrap();
        std::fs::write(root.join("specs/002-b/verification.md"), "pass\n").unwrap();
        std::fs::write(
            root.join("specs/004-draft/spec.md"),
            "# 004\n\n## Supersedes\n\n- `a @AC-1`. Replaced by `@AC-1`.\n",
        )
        .unwrap();

        let repo = Repo::new(root.to_path_buf(), None);
        let checker = Checker::new(&repo).unwrap();
        let a_spec = SpecDir::parse("001-a").unwrap();
        let b_spec = SpecDir::parse("002-b").unwrap();

        let mut draft_findings = Vec::new();
        checker
            .check_retirement_chain(
                &RetirementLink {
                    check: INTEGRITY,
                    location: "specs/002-b/acceptance.lock",
                    source_spec: &b_spec,
                    target_spec: &a_spec,
                    target_tag: "@AC-1",
                    replacement_tag: "@AC-1",
                    replacement_file: None,
                },
                &mut draft_findings,
            )
            .unwrap();
        assert!(draft_findings.is_empty(), "{draft_findings:?}");

        std::fs::write(
            root.join("specs/003-c/spec.md"),
            "# 003\n\n## Supersedes\n\n- `a @AC-1`. Replaced by `@AC-1`.\n",
        )
        .unwrap();
        std::fs::write(root.join("specs/003-c/verification.md"), "pass\n").unwrap();

        let mut start_findings = Vec::new();
        checker
            .check_retirement_chain(
                &RetirementLink {
                    check: INTEGRITY,
                    location: "specs/002-b/acceptance.lock",
                    source_spec: &b_spec,
                    target_spec: &a_spec,
                    target_tag: "@AC-1",
                    replacement_tag: "@AC-1",
                    replacement_file: None,
                },
                &mut start_findings,
            )
            .unwrap();
        assert!(
            start_findings.iter().any(|f| f
                .message
                .contains("scenario 001-a @AC-1 is superseded by more than one spec")),
            "{start_findings:?}"
        );

        std::fs::write(
            root.join("specs/003-c/spec.md"),
            "# 003\n\n## Supersedes\n\n- `b @AC-1`. Replaced by `@AC-1`.\n",
        )
        .unwrap();
        std::fs::write(
            root.join("specs/005-e/spec.md"),
            "# 005\n\n## Supersedes\n\n- `b @AC-1`. Retired.\n",
        )
        .unwrap();
        std::fs::write(root.join("specs/005-e/verification.md"), "pass\n").unwrap();

        let mut continuation_findings = Vec::new();
        checker
            .check_retirement_chain(
                &RetirementLink {
                    check: INTEGRITY,
                    location: "specs/002-b/acceptance.lock",
                    source_spec: &b_spec,
                    target_spec: &a_spec,
                    target_tag: "@AC-1",
                    replacement_tag: "@AC-1",
                    replacement_file: None,
                },
                &mut continuation_findings,
            )
            .unwrap();
        assert!(
            continuation_findings.iter().any(|f| f
                .message
                .contains("replacement 002-b @AC-1 is superseded by more than one spec")),
            "{continuation_findings:?}"
        );
        assert!(
            continuation_findings
                .iter()
                .any(|f| f.message.contains("no matching retirement record")),
            "{continuation_findings:?}"
        );
        assert!(
            continuation_findings
                .iter()
                .any(|f| f.message.contains("without a replacement scenario")),
            "{continuation_findings:?}"
        );
    }

    #[test]
    fn malformed_supersedes_bullet_reports_line_specific_finding() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::create_dir_all(root.join("quality")).unwrap();
        std::fs::write(
            root.join("docs/glossary.md"),
            "| Word | Means |\n|---|---|\n",
        )
        .unwrap();
        std::fs::write(
            root.join("quality/review-rules.yaml"),
            "spec_layout:\n  spec_headings: []\n  plan_headings: []\nscenario_tags: []\nobservable: []\nbanned_phrases: []\nrisk_rules: []\nanti_cheat:\n  code_extensions: [rs]\n  test_paths: []\n  rules: []\n",
        )
        .unwrap();

        let repo = Repo::new(root.to_path_buf(), None);
        let checker = Checker::new(&repo).unwrap();
        let spec_dir = SpecDir::parse("002-new").unwrap();

        let malformed = SpecDoc::from_parts(
            spec_dir.clone(),
            "# 002\n\n## Supersedes\n\n- 001-old AC-1. Replaced by @AC-2.\n".into(),
            None,
            crate::scenarios::Parsed::default(),
        );
        let findings = checker.supersedes(&malformed).unwrap();
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].check, STRUCTURE);
        assert_eq!(
            findings[0].location.as_deref(),
            Some("specs/002-new/spec.md:5")
        );
        assert!(findings[0].message.contains("is malformed"), "{findings:?}");

        let none = SpecDoc::from_parts(
            spec_dir,
            "# 002\n\n## Supersedes\n\nNone.\n".into(),
            None,
            crate::scenarios::Parsed::default(),
        );
        assert!(checker.supersedes(&none).unwrap().is_empty());
    }

    #[test]
    fn delivered_replacement_edge_and_terminal_check_verify_locked_file_hash() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::create_dir_all(root.join("quality")).unwrap();
        std::fs::write(
            root.join("docs/glossary.md"),
            "| Word | Means |\n|---|---|\n",
        )
        .unwrap();
        std::fs::write(
            root.join("quality/review-rules.yaml"),
            "spec_layout:\n  spec_headings: []\n  plan_headings: []\nscenario_tags: []\nobservable: []\nbanned_phrases: []\nrisk_rules: []\nanti_cheat:\n  code_extensions: [rs]\n  test_paths: []\n  rules: []\n",
        )
        .unwrap();

        for (slug, spec_md, test_body) in [
            (
                "001-a",
                "# 001\n",
                "test(\"@AC-1 a\", () => { expect(actual).toBe(\"a\"); });\n",
            ),
            (
                "002-b",
                "# 002\n\n## Supersedes\n\n- `a @AC-1`. Replaced by `@AC-1`.\n",
                "test(\"@AC-1 b\", () => { expect(actual).toBe(\"b\"); });\n",
            ),
            (
                "003-c",
                "# 003\n\n## Supersedes\n\n- `b @AC-1`. Replaced by `@AC-1`.\n",
                "test(\"@AC-1 c\", () => { expect(actual).toBe(\"c\"); });\n",
            ),
        ] {
            std::fs::create_dir_all(root.join(format!("specs/{slug}"))).unwrap();
            std::fs::create_dir_all(root.join(format!("tests/acceptance/{slug}"))).unwrap();
            std::fs::write(root.join(format!("specs/{slug}/spec.md")), spec_md).unwrap();
            std::fs::write(root.join(format!("specs/{slug}/verification.md")), "pass\n").unwrap();
            std::fs::write(
                root.join(format!("tests/acceptance/{slug}/ac1.spec.ts")),
                test_body,
            )
            .unwrap();
        }

        let a_file = "tests/acceptance/001-a/ac1.spec.ts";
        let b_file = "tests/acceptance/002-b/ac1.spec.ts";
        let c_file = "tests/acceptance/003-c/ac1.spec.ts";
        let a_sha = lock::sha256(&root.join(a_file)).unwrap();
        let b_sha = lock::sha256(&root.join(b_file)).unwrap();
        let c_sha = lock::sha256(&root.join(c_file)).unwrap();

        let make_lock = |spec: &str, file: &str, sha: String, retires: Vec<lock::Retired>| Lock {
            version: 1,
            spec: spec.into(),
            base: "HEAD".into(),
            runner: "playwright".into(),
            harness: BTreeMap::new(),
            tests: vec![lock::LockedTest {
                file: file.into(),
                scenario: "@AC-1".into(),
                sha256: sha,
            }],
            retires,
            support: BTreeMap::new(),
        };

        std::fs::write(
            root.join("specs/001-a/acceptance.lock"),
            serde_json::to_string_pretty(&make_lock("001-a", a_file, a_sha.clone(), vec![]))
                .unwrap(),
        )
        .unwrap();
        std::fs::write(
            root.join("specs/002-b/acceptance.lock"),
            serde_json::to_string_pretty(&make_lock(
                "002-b",
                b_file,
                b_sha.clone(),
                vec![lock::Retired {
                    scenario: "a @AC-1".into(),
                    file: a_file.into(),
                    sha256: a_sha,
                    replacement: Some(b_file.into()),
                }],
            ))
            .unwrap(),
        )
        .unwrap();
        std::fs::write(
            root.join("specs/003-c/acceptance.lock"),
            serde_json::to_string_pretty(&make_lock(
                "003-c",
                c_file,
                c_sha,
                vec![lock::Retired {
                    scenario: "b @AC-1".into(),
                    file: b_file.into(),
                    sha256: b_sha,
                    replacement: Some(c_file.into()),
                }],
            ))
            .unwrap(),
        )
        .unwrap();

        let repo = Repo::new(root.to_path_buf(), None);
        let checker = Checker::new(&repo).unwrap();
        let a_spec = SpecDir::parse("001-a").unwrap();
        let b_spec = SpecDir::parse("002-b").unwrap();
        let c_spec = SpecDir::parse("003-c").unwrap();
        let c_locked = Lock::load(&repo, &c_spec).unwrap().unwrap().tests.remove(0);

        let clean_graph = checker.retirement_graph(State::Delivered).unwrap();
        let clean_edges = clean_graph
            .get(&("002-b".to_owned(), "@AC-1".to_owned()))
            .unwrap();
        assert_eq!(clean_edges.len(), 1);
        assert!(matches!(
            &clean_edges[0],
            RetirementEdge::Active {
                spec,
                replacement,
                delivered_replacements: Some(reps),
            } if spec == "003-c" && replacement == "@AC-1" && reps.len() == 1
        ));
        assert!(Checker::locked_test_matches_disk(&repo, &c_spec, &c_locked).unwrap());

        std::fs::write(
            root.join(c_file),
            "test(\"@AC-1 c\", () => { expect(actual).toBe(\"c-edited\"); });\n",
        )
        .unwrap();

        let stale_graph = checker.retirement_graph(State::Delivered).unwrap();
        let stale_edges = stale_graph
            .get(&("002-b".to_owned(), "@AC-1".to_owned()))
            .unwrap();
        assert_eq!(stale_edges.len(), 1);
        assert!(matches!(
            &stale_edges[0],
            RetirementEdge::Active {
                spec,
                replacement,
                delivered_replacements: Some(reps),
            } if spec == "003-c" && replacement == "@AC-1" && reps.len() == 1
        ));
        assert!(!Checker::locked_test_matches_disk(&repo, &c_spec, &c_locked).unwrap());

        let mut stale_findings = Vec::new();
        checker
            .check_retirement_chain(
                &RetirementLink {
                    check: INTEGRITY,
                    location: "specs/002-b/acceptance.lock",
                    source_spec: &b_spec,
                    target_spec: &a_spec,
                    target_tag: "@AC-1",
                    replacement_tag: "@AC-1",
                    replacement_file: None,
                },
                &mut stale_findings,
            )
            .unwrap();
        assert!(
            stale_findings.iter().any(|f| f
                .message
                .contains("terminal replacement 003-c @AC-1 is missing an active locked")),
            "{stale_findings:?}"
        );

        std::fs::write(
            root.join("specs/003-c/disputes.md"),
            format!("# Disputes\n\n## `{c_file}`\n\nStatus: open\n"),
        )
        .unwrap();
        assert!(!Checker::locked_test_matches_disk(&repo, &c_spec, &c_locked).unwrap());

        std::fs::write(
            root.join("specs/003-c/disputes.md"),
            format!("# Disputes\n\n## `{c_file}`\n\nStatus: accepted\n"),
        )
        .unwrap();
        assert!(Checker::locked_test_matches_disk(&repo, &c_spec, &c_locked).unwrap());

        std::fs::remove_file(root.join(c_file)).unwrap();
        assert!(!Checker::locked_test_matches_disk(&repo, &c_spec, &c_locked).unwrap());
    }

    #[cfg(unix)]
    #[test]
    fn retirement_graph_defers_replacement_io_to_used_edges() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::create_dir_all(root.join("quality")).unwrap();
        std::fs::write(
            root.join("docs/glossary.md"),
            "| Word | Means |\n|---|---|\n",
        )
        .unwrap();
        std::fs::write(
            root.join("quality/review-rules.yaml"),
            "spec_layout:\n  spec_headings: []\n  plan_headings: []\nscenario_tags: []\nobservable: []\nbanned_phrases: []\nrisk_rules: []\nanti_cheat:\n  code_extensions: [rs]\n  test_paths: []\n  rules: []\n",
        )
        .unwrap();

        for (slug, spec_md, test_body) in [
            (
                "001-a",
                "# 001\n",
                "test(\"@AC-1 a\", () => { expect(actual).toBe(\"a\"); });\n",
            ),
            (
                "002-b",
                "# 002\n\n## Supersedes\n\n- `a @AC-1`. Replaced by `@AC-1`.\n",
                "test(\"@AC-1 b\", () => { expect(actual).toBe(\"b\"); });\n",
            ),
            (
                "003-c",
                "# 003\n\n## Supersedes\n\n- `b @AC-1`. Replaced by `@AC-1`.\n",
                "test(\"@AC-1 c\", () => { expect(actual).toBe(\"c\"); });\n",
            ),
            (
                "004-u",
                "# 004\n",
                "test(\"@AC-1 u\", () => { expect(actual).toBe(\"u\"); });\n",
            ),
            (
                "005-v",
                "# 005\n\n## Supersedes\n\n- `u @AC-1`. Replaced by `@AC-1`.\n",
                "test(\"@AC-1 v\", () => { expect(actual).toBe(\"v\"); });\n",
            ),
        ] {
            std::fs::create_dir_all(root.join(format!("specs/{slug}"))).unwrap();
            std::fs::create_dir_all(root.join(format!("tests/acceptance/{slug}"))).unwrap();
            std::fs::write(root.join(format!("specs/{slug}/spec.md")), spec_md).unwrap();
            std::fs::write(root.join(format!("specs/{slug}/verification.md")), "pass\n").unwrap();
            std::fs::write(
                root.join(format!("tests/acceptance/{slug}/ac1.spec.ts")),
                test_body,
            )
            .unwrap();
        }

        let a_file = "tests/acceptance/001-a/ac1.spec.ts";
        let b_file = "tests/acceptance/002-b/ac1.spec.ts";
        let c_file = "tests/acceptance/003-c/ac1.spec.ts";
        let u_file = "tests/acceptance/004-u/ac1.spec.ts";
        let v_file = "tests/acceptance/005-v/ac1.spec.ts";
        let a_sha = lock::sha256(&root.join(a_file)).unwrap();
        let b_sha = lock::sha256(&root.join(b_file)).unwrap();
        let c_sha = lock::sha256(&root.join(c_file)).unwrap();
        let u_sha = lock::sha256(&root.join(u_file)).unwrap();
        let v_sha = lock::sha256(&root.join(v_file)).unwrap();

        let make_lock = |spec: &str, file: &str, sha: String, retires: Vec<lock::Retired>| Lock {
            version: 1,
            spec: spec.into(),
            base: "HEAD".into(),
            runner: "playwright".into(),
            harness: BTreeMap::new(),
            tests: vec![lock::LockedTest {
                file: file.into(),
                scenario: "@AC-1".into(),
                sha256: sha,
            }],
            retires,
            support: BTreeMap::new(),
        };

        for (slug, lock) in [
            ("001-a", make_lock("001-a", a_file, a_sha.clone(), vec![])),
            (
                "002-b",
                make_lock(
                    "002-b",
                    b_file,
                    b_sha.clone(),
                    vec![lock::Retired {
                        scenario: "a @AC-1".into(),
                        file: a_file.into(),
                        sha256: a_sha,
                        replacement: Some(b_file.into()),
                    }],
                ),
            ),
            (
                "003-c",
                make_lock(
                    "003-c",
                    c_file,
                    c_sha,
                    vec![lock::Retired {
                        scenario: "b @AC-1".into(),
                        file: b_file.into(),
                        sha256: b_sha,
                        replacement: Some(c_file.into()),
                    }],
                ),
            ),
            ("004-u", make_lock("004-u", u_file, u_sha.clone(), vec![])),
            (
                "005-v",
                make_lock(
                    "005-v",
                    v_file,
                    v_sha,
                    vec![lock::Retired {
                        scenario: "u @AC-1".into(),
                        file: u_file.into(),
                        sha256: u_sha,
                        replacement: Some(v_file.into()),
                    }],
                ),
            ),
        ] {
            std::fs::write(
                root.join(format!("specs/{slug}/acceptance.lock")),
                serde_json::to_string_pretty(&lock).unwrap(),
            )
            .unwrap();
        }

        let v_path = root.join(v_file);
        std::fs::set_permissions(&v_path, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::read(&v_path).is_ok() {
            std::fs::set_permissions(&v_path, std::fs::Permissions::from_mode(0o644)).unwrap();
            return;
        }

        let repo = Repo::new(root.to_path_buf(), None);
        let checker = Checker::new(&repo).unwrap();
        let a_spec = SpecDir::parse("001-a").unwrap();
        let b_spec = SpecDir::parse("002-b").unwrap();

        assert!(checker.retirement_graph(State::Delivered).is_ok());

        let c_path = root.join(c_file);
        std::fs::set_permissions(&c_path, std::fs::Permissions::from_mode(0o000)).unwrap();
        let mut findings = Vec::new();
        let used_err = checker.check_retirement_chain(
            &RetirementLink {
                check: INTEGRITY,
                location: "specs/002-b/acceptance.lock",
                source_spec: &b_spec,
                target_spec: &a_spec,
                target_tag: "@AC-1",
                replacement_tag: "@AC-1",
                replacement_file: None,
            },
            &mut findings,
        );

        std::fs::create_dir_all(root.join("specs/006-d")).unwrap();
        std::fs::write(
            root.join("specs/006-d/spec.md"),
            "# 006\n\n## Supersedes\n\n- `b @AC-1`. Replaced by `@AC-1`.\n",
        )
        .unwrap();
        std::fs::write(root.join("specs/006-d/verification.md"), "pass\n").unwrap();

        let mut ambiguous_findings = Vec::new();
        let ambiguous_res = checker.check_retirement_chain(
            &RetirementLink {
                check: INTEGRITY,
                location: "specs/002-b/acceptance.lock",
                source_spec: &b_spec,
                target_spec: &a_spec,
                target_tag: "@AC-1",
                replacement_tag: "@AC-1",
                replacement_file: None,
            },
            &mut ambiguous_findings,
        );

        std::fs::set_permissions(&c_path, std::fs::Permissions::from_mode(0o644)).unwrap();
        std::fs::set_permissions(&v_path, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(used_err.is_err());
        assert!(ambiguous_res.is_ok(), "{ambiguous_res:?}");
        assert!(
            ambiguous_findings.iter().any(|f| f
                .message
                .contains("replacement 002-b @AC-1 is superseded by more than one spec")),
            "{ambiguous_findings:?}"
        );
        assert!(
            ambiguous_findings
                .iter()
                .any(|f| f.message.contains("no matching retirement record")),
            "{ambiguous_findings:?}"
        );
    }

    #[test]
    fn ambiguous_diamond_chain_stops_at_first_split() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::create_dir_all(root.join("quality")).unwrap();
        std::fs::write(
            root.join("docs/glossary.md"),
            "| Word | Means |\n|---|---|\n",
        )
        .unwrap();
        std::fs::write(
            root.join("quality/review-rules.yaml"),
            "spec_layout:\n  spec_headings: []\n  plan_headings: []\nscenario_tags: []\nobservable: []\nbanned_phrases: []\nrisk_rules: []\nanti_cheat:\n  code_extensions: [rs]\n  test_paths: []\n  rules: []\n",
        )
        .unwrap();

        std::fs::create_dir_all(root.join("specs/001-start")).unwrap();
        std::fs::write(root.join("specs/001-start/spec.md"), "# 001\n").unwrap();
        std::fs::create_dir_all(root.join("specs/002-join0")).unwrap();
        std::fs::write(
            root.join("specs/002-join0/spec.md"),
            "# 002\n\n## Supersedes\n\n- `001-start @AC-1`. Replaced by `@AC-1`.\n",
        )
        .unwrap();

        let mut prev = "002-join0".to_owned();
        let mut next_num = 3u32;
        for stage in 1..=20 {
            let left = format!("{next_num:03}-left{stage}");
            next_num += 1;
            let right = format!("{next_num:03}-right{stage}");
            next_num += 1;
            let join = format!("{next_num:03}-join{stage}");
            next_num += 1;

            for branch in [&left, &right] {
                std::fs::create_dir_all(root.join(format!("specs/{branch}"))).unwrap();
                std::fs::write(
                    root.join(format!("specs/{branch}/spec.md")),
                    format!(
                        "# {branch}\n\n## Supersedes\n\n- `{prev} @AC-1`. Replaced by `@AC-1`.\n"
                    ),
                )
                .unwrap();
            }
            std::fs::create_dir_all(root.join(format!("specs/{join}"))).unwrap();
            std::fs::write(
                root.join(format!("specs/{join}/spec.md")),
                format!(
                    "# {join}\n\n## Supersedes\n\n- `{left} @AC-1`. Replaced by `@AC-1`.\n- `{right} @AC-1`. Replaced by `@AC-1`.\n"
                ),
            )
            .unwrap();
            prev = join;
        }

        let repo = Repo::new(root.to_path_buf(), None);
        let checker = Checker::new(&repo).unwrap();
        let start_spec = SpecDir::parse("001-start").unwrap();
        let join0_spec = SpecDir::parse("002-join0").unwrap();

        let mut findings = Vec::new();
        checker
            .check_retirement_chain(
                &RetirementLink {
                    check: STRUCTURE,
                    location: "specs/002-join0/spec.md:5",
                    source_spec: &join0_spec,
                    target_spec: &start_spec,
                    target_tag: "@AC-1",
                    replacement_tag: "@AC-1",
                    replacement_file: None,
                },
                &mut findings,
            )
            .unwrap();
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(
            findings[0]
                .message
                .contains("replacement 002-join0 @AC-1 is superseded by more than one spec"),
            "{findings:?}"
        );
    }

    #[test]
    fn retirement_chain_rejects_continuation_with_mismatched_retired_file() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::create_dir_all(root.join("quality")).unwrap();
        std::fs::write(
            root.join("docs/glossary.md"),
            "| Word | Means |\n|---|---|\n",
        )
        .unwrap();
        std::fs::write(
            root.join("quality/review-rules.yaml"),
            "spec_layout:\n  spec_headings: []\n  plan_headings: []\nscenario_tags: []\nobservable: []\nbanned_phrases: []\nrisk_rules: []\nanti_cheat:\n  code_extensions: [rs]\n  test_paths: []\n  rules: []\n",
        )
        .unwrap();

        for (slug, spec_md) in [
            ("001-a", "# 001\n"),
            (
                "002-b",
                "# 002\n\n## Supersedes\n\n- `a @AC-1`. Replaced by `@AC-1`.\n",
            ),
            (
                "003-c",
                "# 003\n\n## Supersedes\n\n- `b @AC-1`. Replaced by `@AC-1`.\n",
            ),
        ] {
            std::fs::create_dir_all(root.join(format!("specs/{slug}"))).unwrap();
            std::fs::create_dir_all(root.join(format!("tests/acceptance/{slug}"))).unwrap();
            std::fs::write(root.join(format!("specs/{slug}/spec.md")), spec_md).unwrap();
            std::fs::write(root.join(format!("specs/{slug}/verification.md")), "pass\n").unwrap();
        }

        let a_file = "tests/acceptance/001-a/a1.spec.ts";
        let b1_file = "tests/acceptance/002-b/b1.spec.ts";
        let b2_file = "tests/acceptance/002-b/b2.spec.ts";
        let c_file = "tests/acceptance/003-c/c1.spec.ts";
        std::fs::write(root.join(a_file), "test(\"@AC-1 a\", () => {});\n").unwrap();
        std::fs::write(root.join(b1_file), "test(\"@AC-1 b1\", () => {});\n").unwrap();
        std::fs::write(root.join(b2_file), "test(\"other\", () => {});\n").unwrap();
        std::fs::write(root.join(c_file), "test(\"@AC-1 c\", () => {});\n").unwrap();
        let a_sha = lock::sha256(&root.join(a_file)).unwrap();
        let b1_sha = lock::sha256(&root.join(b1_file)).unwrap();
        let b2_sha = lock::sha256(&root.join(b2_file)).unwrap();
        let c_sha = lock::sha256(&root.join(c_file)).unwrap();

        let b_lock = Lock {
            version: 1,
            spec: "002-b".into(),
            base: "HEAD".into(),
            runner: "playwright".into(),
            harness: BTreeMap::new(),
            tests: vec![
                lock::LockedTest {
                    file: b1_file.into(),
                    scenario: "@AC-1".into(),
                    sha256: b1_sha,
                },
                lock::LockedTest {
                    file: b2_file.into(),
                    scenario: "@AC-1".into(),
                    sha256: b2_sha.clone(),
                },
            ],
            retires: vec![lock::Retired {
                scenario: "a @AC-1".into(),
                file: a_file.into(),
                sha256: a_sha,
                replacement: Some(b1_file.into()),
            }],
            support: BTreeMap::new(),
        };
        let c_lock = Lock {
            version: 1,
            spec: "003-c".into(),
            base: "HEAD".into(),
            runner: "playwright".into(),
            harness: BTreeMap::new(),
            tests: vec![lock::LockedTest {
                file: c_file.into(),
                scenario: "@AC-1".into(),
                sha256: c_sha,
            }],
            retires: vec![lock::Retired {
                scenario: "b @AC-1".into(),
                file: b2_file.into(),
                sha256: b2_sha,
                replacement: Some(c_file.into()),
            }],
            support: BTreeMap::new(),
        };
        std::fs::write(
            root.join("specs/002-b/acceptance.lock"),
            serde_json::to_string_pretty(&b_lock).unwrap(),
        )
        .unwrap();
        std::fs::write(
            root.join("specs/003-c/acceptance.lock"),
            serde_json::to_string_pretty(&c_lock).unwrap(),
        )
        .unwrap();

        let repo = Repo::new(root.to_path_buf(), None);
        let checker = Checker::new(&repo).unwrap();
        let a_spec = SpecDir::parse("001-a").unwrap();
        let b_spec = SpecDir::parse("002-b").unwrap();

        let graph = checker.retirement_graph(State::Delivered).unwrap();
        let edges = graph
            .get(&("002-b".to_owned(), "@AC-1".to_owned()))
            .unwrap();
        assert!(matches!(
            &edges[0],
            RetirementEdge::Active {
                delivered_replacements: Some(reps),
                ..
            } if reps.len() == 1
                && reps[0].retired_file == b2_file
                && reps[0].locked_tests.len() == 1
                && reps[0].locked_tests[0].file == c_file
        ));

        let mut findings = Vec::new();
        checker
            .check_retirement_chain(
                &RetirementLink {
                    check: INTEGRITY,
                    location: "specs/002-b/acceptance.lock",
                    source_spec: &b_spec,
                    target_spec: &a_spec,
                    target_tag: "@AC-1",
                    replacement_tag: "@AC-1",
                    replacement_file: Some(b1_file),
                },
                &mut findings,
            )
            .unwrap();
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(
            findings[0].message.contains(b1_file)
                && findings[0]
                    .message
                    .contains("no matching retirement record"),
            "{findings:?}"
        );
    }
}
