use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use spdx::{Expression, LicenseReq, Licensee, ParseMode};

use crate::error::{Error, Result};
use crate::repo::Repo;

pub const DEPENDENCIES: &str = "dependencies";
pub const POLICY: &str = "quality/dependencies.yaml";
pub const EVIDENCE: &str = "tools/delivery/licence-evidence.json";
pub const CARGO_LOCK: &str = "Cargo.lock";
pub const PNPM_LOCK: &str = "pnpm-lock.yaml";
pub const MAVEN_LOCK: &str = "maven_install.json";

const CARGO_METADATA_ARGS: [&str; 5] = [
    "metadata",
    "--format-version",
    "1",
    "--locked",
    "--all-features",
];

pub type LicenceEvidence = BTreeMap<String, EvidenceEntry>;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceEntry {
    pub licence: String,
    pub source: String,
    #[serde(default)]
    pub usage: Option<Usage>,
    #[serde(default)]
    pub artifact: Option<String>,
    #[serde(default)]
    pub evidence: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum Usage {
    #[serde(rename = "dynamic")]
    Dynamic,
    #[serde(rename = "data-only")]
    DataOnly,
}

impl EvidenceEntry {
    fn has_licence(&self) -> bool {
        !self.licence.trim().is_empty() && !self.source.trim().is_empty()
    }

    fn qualifies(&self, expected: Usage) -> bool {
        self.has_licence()
            && self.usage == Some(expected)
            && self
                .artifact
                .as_deref()
                .is_some_and(|value| !value.trim().is_empty())
            && self
                .evidence
                .as_deref()
                .is_some_and(|value| !value.trim().is_empty())
    }
}

fn load_evidence(tooling: &Path) -> Result<Option<LicenceEvidence>> {
    let path = tooling.join(EVIDENCE);
    if !path.is_file() {
        return Ok(None);
    }
    let text = crate::error::read(&path)?;
    serde_json::from_str(&text)
        .map(Some)
        .map_err(|error| Error::new(format!("{EVIDENCE}: {error}")))
}

fn evidence_key(package: &Package) -> String {
    match package.language {
        Language::Java => format!("maven:{}:{}", package.name, package.version),
        Language::Javascript => format!("npm:{}@{}", package.name, package.version),
        Language::Rust => format!("cargo:{}@{}", package.name, package.version),
    }
}

fn attach_evidence(packages: &mut [Package], evidence: &LicenceEvidence) {
    for package in packages.iter_mut() {
        if package.licence != Licence::Unrecorded {
            continue;
        }
        let key = evidence_key(package);
        if let Some(entry) = evidence.get(&key)
            && entry.has_licence()
        {
            package.licence = Licence::Declared(entry.licence.clone());
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Policy {
    pub licences: Licences,
    #[serde(default)]
    pub one_version_per_library: bool,
    #[serde(default)]
    pub bans: Vec<Ban>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Licences {
    pub allowed: Vec<String>,
    #[serde(default)]
    pub allowed_for_data_only: Vec<String>,
    #[serde(default)]
    pub allowed_dynamically_linked: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Ban {
    pub names: Vec<String>,
    pub language: Option<String>,
    pub because: String,
    #[serde(rename = "use")]
    pub replacement: String,
}

impl Policy {
    pub fn load(root: &Path) -> Result<Self> {
        crate::yaml::load(&root.join(POLICY))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Rust,
    Javascript,
    Java,
}

impl Language {
    fn lockfile(self) -> &'static str {
        match self {
            Self::Rust => CARGO_LOCK,
            Self::Javascript => PNPM_LOCK,
            Self::Java => MAVEN_LOCK,
        }
    }
}

impl fmt::Display for Language {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Rust => "rust",
            Self::Javascript => "javascript",
            Self::Java => "java",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    pub language: Language,
    pub name: String,
    pub version: String,
    pub direct: bool,
    pub licence: Licence,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Licence {
    Declared(String),
    Undeclared,
    Unrecorded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Problem {
    pub level: Level,
    pub rule: &'static str,
    pub location: String,
    pub message: String,
}

impl Problem {
    fn error(rule: &'static str, location: &str, message: impl Into<String>) -> Self {
        Self {
            level: Level::Error,
            rule,
            location: location.to_owned(),
            message: message.into(),
        }
    }

    pub fn evidence(&self) -> String {
        format!("{}: {}: {}", self.location, self.rule, self.message)
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let level = match self.level {
            Level::Error => "error",
            Level::Warning => "warning",
        };
        write!(f, "{level}[{DEPENDENCIES}] {}", self.evidence())
    }
}

pub const BAN: &str = "dependency-ban";
pub const ONE_VERSION: &str = "one-version";
pub const LICENCE: &str = "licence";
pub const UNCHECKED: &str = "unchecked";

pub fn lockfiles(root: &Path) -> Vec<&'static str> {
    [CARGO_LOCK, PNPM_LOCK, MAVEN_LOCK]
        .into_iter()
        .filter(|file| root.join(file).is_file())
        .collect()
}

pub fn check(repo: &Repo) -> Result<Vec<Problem>> {
    let found = lockfiles(&repo.root);
    if found.is_empty() {
        return Ok(Vec::new());
    }
    let policy = Policy::load(&repo.tooling)?;
    let evidence = load_evidence(&repo.tooling)?;
    let mut packages = Vec::new();
    let mut problems = Vec::new();
    if found.contains(&CARGO_LOCK) {
        match cargo_metadata(&repo.root) {
            Ok(metadata) => packages.extend(cargo(&metadata)?),
            Err(error) => problems.push(Problem::error(
                UNCHECKED,
                CARGO_LOCK,
                format!("the Rust dependencies were not checked: {error}"),
            )),
        }
    }
    if found.contains(&PNPM_LOCK) {
        let lock: Value = crate::yaml::load(&repo.root.join(PNPM_LOCK))?;
        let mut locked = pnpm(&lock)?;
        match pnpm_licences(&repo.root) {
            Ok(licences) => {
                let _ = attach_licences(&mut locked, &licences);
                if let Some(map) = &evidence {
                    attach_evidence(&mut locked, map);
                }
            }
            Err(error) => {
                if let Some(map) = &evidence {
                    attach_evidence(&mut locked, map);
                }
                problems.push(Problem::error(
                    UNCHECKED,
                    PNPM_LOCK,
                    format!("the JavaScript licences were not read: {error}; run `pnpm install --frozen-lockfile` first"),
                ));
            }
        }
        packages.extend(locked);
    }
    if found.contains(&MAVEN_LOCK) {
        let lock: Value = serde_json::from_str(&crate::error::read(&repo.root.join(MAVEN_LOCK))?)
            .map_err(|error| Error::new(format!("{MAVEN_LOCK}: {error}")))?;
        let mut maven_packages = maven(&lock);
        if let Some(map) = &evidence {
            attach_evidence(&mut maven_packages, map);
        }
        packages.extend(maven_packages);
    }
    problems.extend(evaluate_with_evidence(
        &policy,
        &packages,
        evidence.as_ref(),
    )?);
    Ok(problems)
}

pub fn evaluate(policy: &Policy, packages: &[Package]) -> Result<Vec<Problem>> {
    evaluate_with_evidence(policy, packages, None)
}

fn evaluate_with_evidence(
    policy: &Policy,
    packages: &[Package],
    evidence: Option<&LicenceEvidence>,
) -> Result<Vec<Problem>> {
    let mut problems = Vec::new();
    for ban in &policy.bans {
        let patterns = ban
            .names
            .iter()
            .map(|name| {
                glob::Pattern::new(name).map_err(|error| {
                    Error::new(format!("{POLICY}: bad ban name {name:?}: {error}"))
                })
            })
            .collect::<Result<Vec<_>>>()?;
        for package in packages.iter().filter(|package| {
            ban.language
                .as_deref()
                .is_none_or(|language| language == package.language.to_string())
        }) {
            if patterns
                .iter()
                .any(|pattern| pattern.matches(&package.name))
            {
                problems.push(Problem::error(
                    BAN,
                    package.language.lockfile(),
                    format!(
                        "{} {} is banned: {}; use {} ({POLICY})",
                        package.name, package.version, ban.because, ban.replacement
                    ),
                ));
            }
        }
    }
    if policy.one_version_per_library {
        let mut versions: BTreeMap<(Language, &str), BTreeSet<&str>> = BTreeMap::new();
        for package in packages.iter().filter(|package| package.direct) {
            versions
                .entry((package.language, package.name.as_str()))
                .or_default()
                .insert(package.version.as_str());
        }
        for ((language, name), found) in versions.iter().filter(|(_, found)| found.len() > 1) {
            problems.push(Problem::error(
                ONE_VERSION,
                language.lockfile(),
                format!(
                    "{name} is a direct dependency at {}; keep one version per library per language ({POLICY})",
                    found.iter().copied().collect::<Vec<_>>().join(", ")
                ),
            ));
        }
    }
    let allow = Allow::new(&policy.licences)?;
    for package in packages {
        let location = package.language.lockfile();
        let named = format!("{} {}", package.name, package.version);
        match &package.licence {
            Licence::Unrecorded => problems.push(Problem::error(
                UNCHECKED,
                location,
                format!("{named} has no recorded licence evidence in {EVIDENCE}"),
            )),
            Licence::Undeclared => problems.push(Problem::error(
                LICENCE,
                location,
                format!("{named} declares no SPDX licence, so the allow-list in {POLICY} cannot be checked"),
            )),
            Licence::Declared(text) => match Expression::parse_mode(text, ParseMode::LAX) {
                Ok(expression) => {
                    let entry = evidence.and_then(|map| map.get(&evidence_key(package)));
                    let qualified_usage = if entry.is_some_and(|e| e.qualifies(Usage::DataOnly)) {
                        Some(Usage::DataOnly)
                    } else if entry.is_some_and(|e| e.qualifies(Usage::Dynamic)) {
                        Some(Usage::Dynamic)
                    } else {
                        None
                    };
                    if !allow.satisfies(&expression, qualified_usage) {
                        let data_only = allow.satisfies(&expression, Some(Usage::DataOnly));
                        let dynamic = allow.satisfies(&expression, Some(Usage::Dynamic));
                        let message = if data_only && dynamic {
                            format!(
                                "{named} is {text}, which {POLICY} allows only for data or when dynamically linked; record data-only or dynamic usage, artifact, and evidence in {EVIDENCE}"
                            )
                        } else if data_only {
                            format!(
                                "{named} is {text}, which {POLICY} allows only for data; record data-only usage, artifact, and evidence in {EVIDENCE}"
                            )
                        } else if dynamic {
                            format!(
                                "{named} is {text}, which {POLICY} allows only when dynamically linked; record dynamic usage, artifact, and evidence in {EVIDENCE}"
                            )
                        } else {
                            format!(
                                "{named} is {text}, which is not on the licence allow-list in {POLICY}"
                            )
                        };
                        problems.push(Problem::error(LICENCE, location, message));
                    }
                }
                Err(error) => problems.push(Problem::error(
                    LICENCE,
                    location,
                    format!("{named} has a licence that is not an SPDX expression ({text:?}): {error}"),
                )),
            },
        }
    }
    Ok(problems)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    Allowed,
    DataOnly,
    DynamicallyLinked,
    Refused,
}

pub struct Allow {
    allowed: Vec<Licensee>,
    data_only: Vec<Licensee>,
    dynamically_linked: Vec<Licensee>,
}

impl Allow {
    pub fn new(licences: &Licences) -> Result<Self> {
        let parse = |names: &[String]| {
            names
                .iter()
                .map(|name| {
                    Licensee::parse(name).map_err(|error| {
                        Error::new(format!(
                            "{POLICY}: {name:?} is not an SPDX licence: {error}"
                        ))
                    })
                })
                .collect::<Result<Vec<_>>>()
        };
        Ok(Self {
            allowed: parse(&licences.allowed)?,
            data_only: parse(&licences.allowed_for_data_only)?,
            dynamically_linked: parse(&licences.allowed_dynamically_linked)?,
        })
    }

    fn satisfies(&self, expression: &Expression, usage: Option<Usage>) -> bool {
        let restricted = match usage {
            Some(Usage::DataOnly) => self.data_only.as_slice(),
            Some(Usage::Dynamic) => self.dynamically_linked.as_slice(),
            None => &[],
        };
        expression.evaluate(|req: &LicenseReq| {
            self.allowed.iter().any(|licensee| licensee.satisfies(req))
                || restricted.iter().any(|licensee| licensee.satisfies(req))
        })
    }

    pub fn classify(&self, text: &str) -> std::result::Result<Class, String> {
        let expression =
            Expression::parse_mode(text, ParseMode::LAX).map_err(|error| error.to_string())?;
        Ok(if self.satisfies(&expression, None) {
            Class::Allowed
        } else if self.satisfies(&expression, Some(Usage::DataOnly)) {
            Class::DataOnly
        } else if self.satisfies(&expression, Some(Usage::Dynamic)) {
            Class::DynamicallyLinked
        } else {
            Class::Refused
        })
    }
}

fn cargo_metadata(root: &Path) -> std::result::Result<Value, String> {
    let output = Command::new("cargo")
        .args(CARGO_METADATA_ARGS)
        .current_dir(root)
        .output()
        .map_err(|error| format!("cannot run cargo: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "`cargo metadata --locked --all-features` failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    serde_json::from_slice(&output.stdout).map_err(|error| format!("cargo metadata: {error}"))
}

pub fn cargo(metadata: &Value) -> Result<Vec<Package>> {
    let members: BTreeSet<&str> = metadata["workspace_members"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let direct: BTreeSet<&str> = metadata["resolve"]["nodes"]
        .as_array()
        .ok_or_else(|| Error::new("cargo metadata has no resolve graph"))?
        .iter()
        .filter(|node| node["id"].as_str().is_some_and(|id| members.contains(id)))
        .flat_map(|node| node["deps"].as_array().into_iter().flatten())
        .filter_map(|dep| dep["pkg"].as_str())
        .collect();
    Ok(metadata["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|package| {
            package["id"]
                .as_str()
                .is_none_or(|id| !members.contains(id))
        })
        .map(|package| {
            let id = package["id"].as_str().unwrap_or_default();
            Package {
                language: Language::Rust,
                name: package["name"].as_str().unwrap_or_default().to_owned(),
                version: package["version"].as_str().unwrap_or_default().to_owned(),
                direct: direct.contains(id),
                licence: package["license"]
                    .as_str()
                    .map_or(Licence::Undeclared, |text| {
                        Licence::Declared(text.to_owned())
                    }),
            }
        })
        .collect())
}

fn pnpm_split_package(spec: &str) -> Option<(&str, &str)> {
    let base = pnpm_version(spec)
        .strip_prefix('/')
        .unwrap_or_else(|| pnpm_version(spec));
    if base.len() < 2 {
        return None;
    }
    let split = base[1..].rfind('@')? + 1;
    let name = &base[..split];
    let version = &base[split + 1..];
    (!name.is_empty() && !version.is_empty()).then_some((name, version))
}

fn pnpm_direct_target<'a>(alias: &'a str, raw_version: &'a str) -> Option<(&'a str, &'a str)> {
    if raw_version.is_empty()
        || raw_version.starts_with("link:")
        || raw_version.starts_with("file:")
    {
        return None;
    }
    let target = raw_version.strip_prefix("npm:").unwrap_or(raw_version);
    let base = pnpm_version(target);
    if base.is_empty() {
        return None;
    }
    if let Some((underlying, version)) = pnpm_split_package(base) {
        Some((underlying, version))
    } else {
        Some((alias, base))
    }
}

pub fn pnpm(lock: &Value) -> Result<Vec<Package>> {
    let mut direct: BTreeSet<(String, String)> = BTreeSet::new();
    for importer in lock["importers"]
        .as_object()
        .into_iter()
        .flat_map(|map| map.values())
    {
        for section in [
            "dependencies",
            "devDependencies",
            "optionalDependencies",
            "peerDependencies",
        ] {
            for (name, entry) in importer[section].as_object().into_iter().flatten() {
                let version = entry["version"].as_str().unwrap_or_default();
                if let Some((pkg_name, pkg_version)) = pnpm_direct_target(name, version) {
                    direct.insert((pkg_name.to_owned(), pkg_version.to_owned()));
                }
            }
        }
    }
    let packages = lock["packages"]
        .as_object()
        .ok_or_else(|| Error::new(format!("{PNPM_LOCK} has no packages")))?;
    let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
    let mut out = Vec::new();
    for key in packages.keys() {
        let Some((name, version)) = pnpm_split_package(key) else {
            continue;
        };
        let identity = (name.to_owned(), version.to_owned());
        if !seen.insert(identity.clone()) {
            continue;
        }
        out.push(Package {
            language: Language::Javascript,
            name: identity.0.clone(),
            version: identity.1.clone(),
            direct: direct.contains(&identity),
            licence: Licence::Unrecorded,
        });
    }
    Ok(out)
}

fn pnpm_version(version: &str) -> &str {
    version.split('(').next().unwrap_or(version)
}

fn pnpm_licences(root: &Path) -> std::result::Result<Value, String> {
    let output = Command::new("pnpm")
        .args([
            "--config.ignore-pnpmfile=true",
            "--config.manage-package-manager-versions=false",
            "licenses",
            "list",
            "--json",
        ])
        .current_dir(root)
        .env("npm_config_ignore_pnpmfile", "true")
        .env("pnpm_config_ignore_pnpmfile", "true")
        .env("npm_config_manage_package_manager_versions", "false")
        .env("pnpm_config_manage_package_manager_versions", "false")
        .output()
        .map_err(|error| format!("cannot run pnpm: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "`pnpm licenses list --json` failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    serde_json::from_slice(&output.stdout).map_err(|error| format!("pnpm licenses: {error}"))
}

pub fn attach_licences(packages: &mut [Package], licences: &Value) -> usize {
    let mut found: BTreeMap<(&str, &str), &str> = BTreeMap::new();
    for entry in licences
        .as_object()
        .into_iter()
        .flat_map(|map| map.values())
        .flat_map(|list| list.as_array().into_iter().flatten())
    {
        let name = entry["name"].as_str().unwrap_or_default();
        let licence = entry["license"].as_str().unwrap_or_default();
        for version in entry["versions"].as_array().into_iter().flatten() {
            if let Some(version) = version.as_str() {
                found.insert((name, version), licence);
            }
        }
    }
    let mut missing = 0;
    for package in packages.iter_mut() {
        package.licence = match found.get(&(package.name.as_str(), package.version.as_str())) {
            None => {
                missing += 1;
                Licence::Unrecorded
            }
            Some(&"" | &"Unknown") => Licence::Undeclared,
            Some(text) => Licence::Declared((*text).to_owned()),
        };
    }
    missing
}

pub fn maven(lock: &Value) -> Vec<Package> {
    lock["artifacts"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(name, artifact)| Package {
            language: Language::Java,
            name: name.clone(),
            version: artifact["version"].as_str().unwrap_or_default().to_owned(),
            direct: false,
            licence: Licence::Unrecorded,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn policy() -> Policy {
        crate::yaml::parse(
            r#"
licences:
  allowed: [MIT, Apache-2.0, Apache-2.0 WITH LLVM-exception, BSD-3-Clause]
  allowed_for_data_only: [CC-BY-4.0]
  allowed_dynamically_linked: [LGPL-3.0-or-later]
one_version_per_library: true
bans:
  - names: ["@cucumber/cucumber", "io.cucumber:*"]
    because: a step-definition layer asserts nothing
    use: an ordinary test
  - names: ["gherkin"]
    language: rust
    because: unmaintained
    use: "@cucumber/gherkin"
"#,
        )
        .unwrap()
    }

    fn package(language: Language, name: &str, version: &str, licence: &str) -> Package {
        Package {
            language,
            name: name.into(),
            version: version.into(),
            direct: true,
            licence: Licence::Declared(licence.into()),
        }
    }

    fn rules(problems: &[Problem]) -> Vec<(Level, &str, String)> {
        problems
            .iter()
            .map(|problem| (problem.level, problem.rule, problem.message.clone()))
            .collect()
    }

    #[test]
    fn a_banned_library_is_named_with_the_replacement() {
        let problems = evaluate(
            &policy(),
            &[
                package(Language::Javascript, "@cucumber/cucumber", "12.0.0", "MIT"),
                package(Language::Java, "io.cucumber:cucumber-java", "7.0.0", "MIT"),
                package(Language::Javascript, "@cucumber/gherkin", "43.1.0", "MIT"),
            ],
        )
        .unwrap();
        assert_eq!(
            problems.iter().map(Problem::to_string).collect::<Vec<_>>(),
            [
                "error[dependencies] pnpm-lock.yaml: dependency-ban: @cucumber/cucumber 12.0.0 is banned: a step-definition layer asserts nothing; use an ordinary test (quality/dependencies.yaml)",
                "error[dependencies] maven_install.json: dependency-ban: io.cucumber:cucumber-java 7.0.0 is banned: a step-definition layer asserts nothing; use an ordinary test (quality/dependencies.yaml)",
            ]
        );
    }

    #[test]
    fn a_ban_for_one_language_leaves_the_others_alone() {
        let problems = evaluate(
            &policy(),
            &[
                package(Language::Rust, "gherkin", "0.14.0", "MIT"),
                package(Language::Javascript, "gherkin", "9.0.0", "MIT"),
            ],
        )
        .unwrap();
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].location, "Cargo.lock");
    }

    #[test]
    fn two_versions_of_a_direct_dependency_are_refused() {
        let mut transitive = package(Language::Javascript, "ignore", "5.3.2", "MIT");
        transitive.direct = false;
        let problems = evaluate(
            &policy(),
            &[
                package(Language::Javascript, "zod", "4.6.7", "MIT"),
                package(Language::Javascript, "zod", "3.25.0", "MIT"),
                package(Language::Rust, "zod", "1.0.0", "MIT"),
                transitive,
                package(Language::Javascript, "ignore", "7.0.5", "MIT"),
            ],
        )
        .unwrap();
        assert_eq!(
            rules(&problems),
            [(
                Level::Error,
                ONE_VERSION,
                "zod is a direct dependency at 3.25.0, 4.6.7; keep one version per library per language (quality/dependencies.yaml)".to_owned()
            )]
        );
    }

    #[test]
    fn licences_are_classified_by_the_allow_lists() {
        let allow = Allow::new(&policy().licences).unwrap();
        for (text, class) in [
            ("MIT", Class::Allowed),
            ("MIT/Apache-2.0", Class::Allowed),
            ("MIT OR GPL-3.0-only", Class::Allowed),
            ("(Apache-2.0 OR MIT) AND BSD-3-Clause", Class::Allowed),
            ("Apache-2.0 WITH LLVM-exception", Class::Allowed),
            ("MIT AND GPL-3.0-only", Class::Refused),
            ("GPL-3.0-only", Class::Refused),
            ("CC-BY-4.0", Class::DataOnly),
            ("LGPL-3.0-or-later", Class::DynamicallyLinked),
            ("CC-BY-4.0 AND LGPL-3.0-or-later", Class::Refused),
        ] {
            assert_eq!(allow.classify(text), Ok(class), "{text}");
        }
        assert!(allow.classify("not a licence at all").is_err());
    }

    #[test]
    fn compound_restricted_licences_require_qualified_sets_for_and_and_or() {
        let evidence: LicenceEvidence = serde_json::from_value(json!({
            "npm:both-dyn@1.0.0": {
                "licence": "CC-BY-4.0 AND LGPL-3.0-or-later",
                "source": "https://registry.npmjs.org/both-dyn/1.0.0",
                "usage": "dynamic",
                "artifact": "both-dyn@1.0.0 lib/both.node",
                "evidence": "objdump -p reports NEEDED libfoo.so"
            },
            "npm:both-data@1.0.0": {
                "licence": "CC-BY-4.0 AND LGPL-3.0-or-later",
                "source": "https://registry.npmjs.org/both-data/1.0.0",
                "usage": "data-only",
                "artifact": "both-data@1.0.0 data/table.json",
                "evidence": "JSON data tables only"
            },
            "npm:either-dyn@1.0.0": {
                "licence": "CC-BY-4.0 OR LGPL-3.0-or-later",
                "source": "https://registry.npmjs.org/either-dyn/1.0.0",
                "usage": "dynamic",
                "artifact": "either-dyn@1.0.0 lib/either.node",
                "evidence": "objdump -p reports NEEDED libfoo.so"
            },
            "npm:either-data@1.0.0": {
                "licence": "CC-BY-4.0 OR LGPL-3.0-or-later",
                "source": "https://registry.npmjs.org/either-data/1.0.0",
                "usage": "data-only",
                "artifact": "either-data@1.0.0 data/table.json",
                "evidence": "JSON data tables only"
            }
        }))
        .unwrap();
        let packages = vec![
            package(
                Language::Javascript,
                "both-dyn",
                "1.0.0",
                "CC-BY-4.0 AND LGPL-3.0-or-later",
            ),
            package(
                Language::Javascript,
                "both-data",
                "1.0.0",
                "CC-BY-4.0 AND LGPL-3.0-or-later",
            ),
            package(
                Language::Javascript,
                "either-dyn",
                "1.0.0",
                "CC-BY-4.0 OR LGPL-3.0-or-later",
            ),
            package(
                Language::Javascript,
                "either-data",
                "1.0.0",
                "CC-BY-4.0 OR LGPL-3.0-or-later",
            ),
            package(
                Language::Javascript,
                "either-unqualified",
                "1.0.0",
                "CC-BY-4.0 OR LGPL-3.0-or-later",
            ),
        ];
        let problems = evaluate_with_evidence(&policy(), &packages, Some(&evidence)).unwrap();
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(
            problems
                .iter()
                .any(|p| p.rule == LICENCE && p.message.contains("both-dyn 1.0.0"))
        );
        assert!(
            problems
                .iter()
                .any(|p| p.rule == LICENCE && p.message.contains("both-data 1.0.0"))
        );
        assert!(
            problems
                .iter()
                .any(|p| p.rule == LICENCE && p.message.contains("either-unqualified 1.0.0"))
        );
    }

    #[test]
    fn a_refused_missing_or_unqualified_restricted_licence_is_an_error() {
        let mut undeclared = package(Language::Rust, "mystery", "0.1.0", "");
        undeclared.licence = Licence::Undeclared;
        let problems = evaluate(
            &policy(),
            &[
                package(Language::Rust, "copyleft", "1.0.0", "GPL-3.0-only"),
                package(Language::Javascript, "caniuse-lite", "1.0.1", "CC-BY-4.0"),
                package(
                    Language::Javascript,
                    "@img/sharp-wasm32",
                    "0.35.6",
                    "Apache-2.0 AND LGPL-3.0-or-later AND MIT",
                ),
                undeclared,
            ],
        )
        .unwrap();
        assert_eq!(
            problems
                .iter()
                .map(|problem| (problem.level, problem.rule))
                .collect::<Vec<_>>(),
            [
                (Level::Error, LICENCE),
                (Level::Error, LICENCE),
                (Level::Error, LICENCE),
                (Level::Error, LICENCE),
            ]
        );
        assert!(
            problems[0]
                .message
                .contains("not on the licence allow-list")
        );
        assert!(problems[1].message.contains("allows only for data"));
        assert!(
            problems[2]
                .message
                .contains("allows only when dynamically linked")
        );
        assert!(problems[3].message.contains("declares no SPDX licence"));
    }

    #[test]
    fn cargo_metadata_includes_all_features_and_locked() {
        assert_eq!(
            CARGO_METADATA_ARGS,
            [
                "metadata",
                "--format-version",
                "1",
                "--locked",
                "--all-features"
            ]
        );
    }

    #[test]
    fn licence_evidence_satisfies_maven_uninstalled_npm_and_qualified_restricted_licences() {
        let evidence: LicenceEvidence = serde_json::from_value(json!({
            "maven:org.example:good:1.0.0": {
                "licence": "Apache-2.0",
                "source": "https://repo.maven.apache.org/maven2/org/example/good/1.0.0/good-1.0.0.pom"
            },
            "maven:org.example:bad:1.0.0": {
                "licence": "GPL-2.0-only WITH Classpath-exception-2.0",
                "source": "https://repo.maven.apache.org/maven2/org/example/bad/1.0.0/bad-1.0.0.pom"
            },
            "npm:@img/sharp-libvips-linux-x64@1.3.5": {
                "licence": "LGPL-3.0-or-later",
                "source": "https://registry.npmjs.org/@img/sharp-libvips-linux-x64/1.3.5",
                "usage": "dynamic",
                "artifact": "@img/sharp-linux-x64@0.35.6 package/lib/sharp.node",
                "evidence": "objdump -p reports NEEDED libvips-cpp.so"
            },
            "npm:caniuse-lite@1.0.0": {
                "licence": "CC-BY-4.0",
                "source": "https://registry.npmjs.org/caniuse-lite/1.0.0",
                "usage": "data-only",
                "artifact": "caniuse-lite@1.0.0 data/features",
                "evidence": "JSON data tables only"
            },
            "npm:caniuse-lite@2.0.0": {
                "licence": "CC-BY-4.0",
                "source": "https://registry.npmjs.org/caniuse-lite/2.0.0"
            }
        }))
        .unwrap();
        let mut packages = vec![
            Package {
                language: Language::Java,
                name: "org.example:good".into(),
                version: "1.0.0".into(),
                direct: false,
                licence: Licence::Unrecorded,
            },
            Package {
                language: Language::Java,
                name: "org.example:bad".into(),
                version: "1.0.0".into(),
                direct: false,
                licence: Licence::Unrecorded,
            },
            Package {
                language: Language::Java,
                name: "org.example:missing".into(),
                version: "1.0.0".into(),
                direct: false,
                licence: Licence::Unrecorded,
            },
            Package {
                language: Language::Javascript,
                name: "@img/sharp-libvips-linux-x64".into(),
                version: "1.3.5".into(),
                direct: false,
                licence: Licence::Unrecorded,
            },
            Package {
                language: Language::Javascript,
                name: "caniuse-lite".into(),
                version: "1.0.0".into(),
                direct: false,
                licence: Licence::Declared("CC-BY-4.0".into()),
            },
            Package {
                language: Language::Javascript,
                name: "caniuse-lite".into(),
                version: "2.0.0".into(),
                direct: false,
                licence: Licence::Declared("CC-BY-4.0".into()),
            },
        ];
        attach_evidence(&mut packages, &evidence);
        let problems = evaluate_with_evidence(&policy(), &packages, Some(&evidence)).unwrap();
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(problems.iter().all(|p| p.level == Level::Error));
        assert!(
            problems
                .iter()
                .any(|p| p.message.contains("org.example:bad"))
        );
        assert!(
            problems
                .iter()
                .any(|p| p.rule == UNCHECKED && p.message.contains("org.example:missing"))
        );
        assert!(
            problems
                .iter()
                .any(|p| p.rule == LICENCE && p.message.contains("caniuse-lite 2.0.0"))
        );
    }

    #[test]
    fn cargo_direct_dependencies_come_from_the_workspace_members() {
        let metadata = json!({
            "workspace_members": ["path+file:///w/cli#0.0.0"],
            "packages": [
                {"id": "path+file:///w/cli#0.0.0", "name": "cli", "version": "0.0.0", "license": "MIT", "source": null},
                {"id": "registry+x#clap@4.6.0", "name": "clap", "version": "4.6.0", "license": "MIT OR Apache-2.0", "source": "registry+x"},
                {"id": "registry+x#anstream@1.0.0", "name": "anstream", "version": "1.0.0", "license": null, "source": "registry+x"}
            ],
            "resolve": {"nodes": [
                {"id": "path+file:///w/cli#0.0.0", "deps": [{"pkg": "registry+x#clap@4.6.0"}]},
                {"id": "registry+x#clap@4.6.0", "deps": [{"pkg": "registry+x#anstream@1.0.0"}]}
            ]}
        });
        assert_eq!(
            cargo(&metadata).unwrap(),
            [
                Package {
                    language: Language::Rust,
                    name: "clap".into(),
                    version: "4.6.0".into(),
                    direct: true,
                    licence: Licence::Declared("MIT OR Apache-2.0".into()),
                },
                Package {
                    language: Language::Rust,
                    name: "anstream".into(),
                    version: "1.0.0".into(),
                    direct: false,
                    licence: Licence::Undeclared,
                },
            ]
        );
    }

    #[test]
    fn pnpm_packages_carry_their_importers_and_installed_licences() {
        let lock: Value = crate::yaml::parse(
            r#"
lockfileVersion: '9.0'
importers:
  apps/web:
    dependencies:
      '@aperture/platform':
        specifier: workspace:*
        version: link:../../libs/ts/platform
      next:
        specifier: 16.4.6
        version: 16.4.6(react@19.3.1)
packages:
  '@scope/thing@1.2.3':
    resolution: {integrity: sha512-x}
  next@16.4.6:
    resolution: {integrity: sha512-y}
  '@img/sharp-darwin-arm64@0.34.5':
    resolution: {integrity: sha512-z}
"#,
        )
        .unwrap();
        let mut packages = pnpm(&lock).unwrap();
        packages.sort_by(|a, b| a.name.cmp(&b.name));
        let missing = attach_licences(
            &mut packages,
            &json!({
                "MIT": [{"name": "next", "versions": ["16.4.6"], "license": "MIT"}],
                "Unknown": [{"name": "@scope/thing", "versions": ["1.2.3"], "license": "Unknown"}]
            }),
        );
        assert_eq!(missing, 1);
        assert_eq!(
            packages
                .iter()
                .map(|p| (
                    p.name.as_str(),
                    p.version.as_str(),
                    p.direct,
                    p.licence.clone()
                ))
                .collect::<Vec<_>>(),
            [
                (
                    "@img/sharp-darwin-arm64",
                    "0.34.5",
                    false,
                    Licence::Unrecorded
                ),
                ("@scope/thing", "1.2.3", false, Licence::Undeclared),
                ("next", "16.4.6", true, Licence::Declared("MIT".into())),
            ]
        );
    }

    #[test]
    fn pnpm_resolves_underlying_aliases_scoped_aliases_and_peers() {
        let lock: Value = crate::yaml::parse(
            r#"
lockfileVersion: '9.0'
importers:
  apps/web:
    dependencies:
      zod:
        specifier: ^4.6.7
        version: 4.6.7
      legacy-zod:
        specifier: npm:zod@3.25.0
        version: zod@3.25.0
      '@my/cuke-alias':
        specifier: npm:@cucumber/cucumber@12.0.0
        version: '@cucumber/cucumber@12.0.0(@types/node@24.0.0)'
    peerDependencies:
      react:
        specifier: ^19.3.1
        version: 19.3.1(scheduler@0.25.0)
packages:
  zod@4.6.7:
    resolution: {integrity: sha512-a}
  zod@3.25.0:
    resolution: {integrity: sha512-b}
  '@cucumber/cucumber@12.0.0(@types/node@24.0.0)':
    resolution: {integrity: sha512-c}
  react@19.3.1:
    resolution: {integrity: sha512-d}
"#,
        )
        .unwrap();
        let mut packages = pnpm(&lock).unwrap();
        for pkg in &mut packages {
            pkg.licence = Licence::Declared("MIT".into());
        }
        assert!(
            packages.iter().all(|p| p.direct),
            "all underlying aliased/scoped/peer packages should be marked direct: {packages:?}"
        );
        let problems = evaluate(&policy(), &packages).unwrap();
        assert!(
            problems
                .iter()
                .any(|p| p.rule == ONE_VERSION && p.message.contains("zod")),
            "{problems:?}"
        );
        assert!(
            problems
                .iter()
                .any(|p| p.rule == BAN && p.message.contains("@cucumber/cucumber")),
            "{problems:?}"
        );
    }

    #[test]
    fn cargo_includes_non_workspace_path_dependencies_in_inventory() {
        let metadata = json!({
            "workspace_members": ["path+file:///w/cli#0.0.0"],
            "packages": [
                {"id": "path+file:///w/cli#0.0.0", "name": "cli", "version": "0.0.0", "license": "MIT", "source": null},
                {"id": "path+file:///external/gherkin#0.14.0", "name": "gherkin", "version": "0.14.0", "license": "GPL-3.0-only", "source": null},
                {"id": "path+file:///external/helper#1.0.0", "name": "helper", "version": "1.0.0", "license": "MIT", "source": null}
            ],
            "resolve": {"nodes": [
                {"id": "path+file:///w/cli#0.0.0", "deps": [{"pkg": "path+file:///external/gherkin#0.14.0"}]},
                {"id": "path+file:///external/gherkin#0.14.0", "deps": [{"pkg": "path+file:///external/helper#1.0.0"}]}
            ]}
        });
        let packages = cargo(&metadata).unwrap();
        assert_eq!(
            packages,
            [
                Package {
                    language: Language::Rust,
                    name: "gherkin".into(),
                    version: "0.14.0".into(),
                    direct: true,
                    licence: Licence::Declared("GPL-3.0-only".into()),
                },
                Package {
                    language: Language::Rust,
                    name: "helper".into(),
                    version: "1.0.0".into(),
                    direct: false,
                    licence: Licence::Declared("MIT".into()),
                },
            ]
        );
        let problems = evaluate(&policy(), &packages).unwrap();
        assert!(
            problems
                .iter()
                .any(|p| p.rule == BAN && p.message.contains("gherkin")),
            "{problems:?}"
        );
        assert!(
            problems
                .iter()
                .any(|p| p.rule == LICENCE && p.message.contains("gherkin 0.14.0")),
            "{problems:?}"
        );
    }

    #[test]
    fn maven_artifacts_are_named_group_and_artifact() {
        let packages = maven(&json!({
            "artifacts": {"io.cucumber:cucumber-java": {"version": "7.0.0"}}
        }));
        assert_eq!(packages[0].name, "io.cucumber:cucumber-java");
        assert_eq!(packages[0].version, "7.0.0");
    }
}
