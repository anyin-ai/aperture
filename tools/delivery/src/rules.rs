use std::collections::BTreeMap;
use std::path::Path;

use glob::{MatchOptions, Pattern};
use serde::Deserialize;

use crate::error::{Error, Result};
use crate::spec_dir::SpecDir;

pub const ROLES: &str = "quality/roles.yaml";
pub const REVIEW_RULES: &str = "quality/review-rules.yaml";
pub const THRESHOLDS: &str = "quality/thresholds.yaml";

#[derive(Debug, Clone)]
pub struct Globs(Vec<Pattern>);

const OPTIONS: MatchOptions = MatchOptions {
    case_sensitive: true,
    require_literal_separator: true,
    require_literal_leading_dot: false,
};

impl Globs {
    pub fn new<S: AsRef<str>>(patterns: &[S]) -> Result<Self> {
        patterns
            .iter()
            .map(|pattern| {
                Pattern::new(pattern.as_ref()).map_err(|error| {
                    Error::new(format!("bad path pattern {:?}: {error}", pattern.as_ref()))
                })
            })
            .collect::<Result<_>>()
            .map(Self)
    }

    pub fn matches(&self, path: &str) -> bool {
        self.0
            .iter()
            .any(|pattern| pattern.matches_with(path, OPTIONS))
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Roles {
    pub protected_paths: Vec<String>,
    pub roles: BTreeMap<String, Role>,
    pub commit_trailers: CommitTrailers,
    #[serde(default)]
    pub model_families: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Role {
    pub reads: Vec<String>,
    pub writes: Vec<String>,
    #[serde(default)]
    pub never_writes: Vec<String>,
    #[serde(default)]
    pub may_also_write: Vec<MayAlsoWrite>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MayAlsoWrite {
    pub when: String,
    pub paths: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CommitTrailers {
    pub required: Vec<String>,
    pub maintenance_required: Vec<String>,
}

impl Roles {
    pub fn load(root: &Path) -> Result<Self> {
        crate::yaml::load(&root.join(ROLES))
    }

    pub fn role(&self, name: &str) -> Option<&Role> {
        self.roles.get(name)
    }

    pub fn may_write(&self, role: &Role, spec: &str, path: &str) -> Result<bool> {
        if !is_safe_spec_pattern(spec) {
            return Err(Error::new(format!(
                "unsafe spec name {spec:?} for path rule interpolation"
            )));
        }
        let expand = |patterns: &[String]| -> Vec<String> {
            patterns
                .iter()
                .flat_map(|pattern| {
                    if pattern == "protected_paths" {
                        self.protected_paths.clone()
                    } else {
                        vec![pattern.replace("{spec}", spec)]
                    }
                })
                .collect()
        };
        let mut writes = expand(&role.writes);
        writes.extend(
            role.may_also_write
                .iter()
                .filter(|extra| !extra.paths.contains(' '))
                .map(|extra| extra.paths.replace("{spec}", spec)),
        );
        let never = expand(&role.never_writes);
        Ok(Globs::new(&writes)?.matches(path) && !Globs::new(&never)?.matches(path))
    }

    pub fn family(&self, model: &str) -> Result<Option<String>> {
        for (family, patterns) in &self.model_families {
            if Globs::new(patterns)?.matches(model) {
                return Ok(Some(family.clone()));
            }
        }
        Ok(None)
    }
}

fn is_safe_spec_pattern(spec: &str) -> bool {
    spec == "*"
        || SpecDir::parse(spec).is_some_and(|dir| dir.has_valid_slug())
        || (spec.len() == 3 && spec.bytes().all(|byte| byte.is_ascii_digit()))
        || SpecDir::is_valid_slug(spec)
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReviewRules {
    pub spec_layout: SpecLayout,
    pub scenario_tags: Vec<String>,
    pub observable: Vec<String>,
    pub banned_phrases: Vec<BannedPhrase>,
    pub risk_rules: Vec<RiskRule>,
    pub anti_cheat: AntiCheat,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SpecLayout {
    pub spec_headings: Vec<String>,
    pub plan_headings: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BannedPhrase {
    pub phrase: String,
    #[serde(rename = "use")]
    pub replacement: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RiskRule {
    pub paths: Vec<String>,
    pub reason: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AntiCheat {
    pub code_extensions: Vec<String>,
    pub test_paths: Vec<String>,
    #[serde(default)]
    pub ignore_paths: Vec<String>,
    pub rules: Vec<AntiCheatRule>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AntiCheatRule {
    pub id: String,
    pub applies_to: Scope,
    #[serde(default)]
    pub lines: LineKind,
    pub pattern: String,
    #[serde(default)]
    pub unless: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    Test,
    Product,
    Any,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LineKind {
    #[default]
    Added,
    Removed,
}

impl ReviewRules {
    pub fn load(root: &Path) -> Result<Self> {
        crate::yaml::load(&root.join(REVIEW_RULES))
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Thresholds {
    pub tiers: BTreeMap<String, TierThresholds>,
    pub mutation_scope: Vec<String>,
    pub static_analysis: StaticAnalysis,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TierThresholds {
    pub mutation: MutationThreshold,
    pub new_flaky_acceptance_tests: u64,
    pub verifiers: u64,
    pub verifier_model_family: String,
    pub human_code_read: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MutationThreshold {
    pub score: f64,
    pub minimum_mutants: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct StaticAnalysis {
    pub max_errors: u64,
}

impl Thresholds {
    pub fn load(root: &Path) -> Result<Self> {
        crate::yaml::load(&root.join(THRESHOLDS))
    }

    pub fn tier(&self, tier: u8) -> Option<&TierThresholds> {
        self.tiers.get(&tier.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROLES_YAML: &str = r"
protected_paths:
  - tests/acceptance/**
  - quality/**
roles:
  implementer:
    reads: ['**']
    writes: ['**']
    never_writes:
      - protected_paths
      - specs/*/spec.md
    may_also_write:
      - when: an acceptance test contradicts its scenario
        paths: specs/{spec}/disputes.md
  test-author:
    reads: ['**']
    writes:
      - tests/acceptance/{spec}/**
      - specs/{spec}/acceptance.lock
    may_also_write:
      - when: the spec lists a scenario under Supersedes
        paths: the retiring entry in specs/{spec}/acceptance.lock only
commit_trailers:
  required: [Spec, Role, Session, Agent, Model]
  maintenance_required: [Role]
model_families:
  claude: ['claude-*']
  gpt: ['gpt-*']
";

    fn roles() -> Roles {
        crate::yaml::parse(ROLES_YAML).unwrap()
    }

    fn may(roles: &Roles, role: &Role, path: &str) -> bool {
        roles.may_write(role, "001-good", path).unwrap()
    }

    #[test]
    fn protected_paths_expand_in_never_writes() {
        let roles = roles();
        let implementer = roles.role("implementer").unwrap();
        assert!(may(&roles, implementer, "apps/cli/src/main.rs"));
        assert!(!may(
            &roles,
            implementer,
            "tests/acceptance/001-good/a.spec.ts"
        ));
        assert!(!may(&roles, implementer, "quality/roles.yaml"));
        assert!(!may(&roles, implementer, "specs/001-good/spec.md"));
    }

    #[test]
    fn the_spec_variable_limits_writes_to_one_spec() {
        let roles = roles();
        let author = roles.role("test-author").unwrap();
        assert!(may(&roles, author, "tests/acceptance/001-good/a.spec.ts"));
        assert!(!may(&roles, author, "tests/acceptance/002-other/a.spec.ts"));
        assert!(!may(&roles, author, "README.md"));
    }

    #[test]
    fn may_also_write_adds_a_path_but_not_a_description() {
        let roles = roles();
        let implementer = roles.role("implementer").unwrap();
        assert!(may(&roles, implementer, "specs/001-good/disputes.md"));
        let author = roles.role("test-author").unwrap();
        assert!(may(&roles, author, "specs/001-good/acceptance.lock"));
    }

    #[test]
    fn a_model_maps_to_its_family() {
        let roles = roles();
        assert_eq!(
            roles.family("claude-opus-5-5-high").unwrap().as_deref(),
            Some("claude")
        );
        assert_eq!(roles.family("gpt-5.6-sol").unwrap().as_deref(), Some("gpt"));
        assert_eq!(roles.family("gemini-4").unwrap(), None);
    }

    #[test]
    fn double_star_crosses_directories_and_single_star_does_not() {
        let globs = Globs::new(&["specs/*/acceptance.lock", ".github/**"]).unwrap();
        assert!(globs.matches("specs/001-good/acceptance.lock"));
        assert!(!globs.matches("specs/a/b/acceptance.lock"));
        assert!(globs.matches(".github/workflows/ci.yml"));
    }

    #[test]
    fn unsafe_spec_names_are_rejected_before_glob_interpolation() {
        let roles = roles();
        let author = roles.role("test-author").unwrap();
        for bad in [
            "002-*",
            "**",
            "002-?",
            "002-[a-z]",
            "../002-other",
            "002-a/b",
            "",
        ] {
            assert!(
                roles
                    .may_write(author, bad, "tests/acceptance/002-other/a.spec.ts")
                    .is_err(),
                "{bad:?}"
            );
        }
        assert!(
            roles
                .may_write(author, "*", "tests/acceptance/002-other/a.spec.ts")
                .unwrap()
        );
        assert!(
            !roles
                .may_write(author, "001", "tests/acceptance/002-other/a.spec.ts")
                .unwrap()
        );
        assert!(
            !roles
                .may_write(author, "good", "tests/acceptance/002-other/a.spec.ts")
                .unwrap()
        );
    }
}
