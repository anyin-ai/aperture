use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;

use crate::error::{Error, Result};
use crate::finding::Finding;
use crate::git::{self, Commit};
use crate::repo::{Repo, SpecDir};
use crate::rules::{Globs, ReviewRules, Roles};
use crate::spec::SpecDoc;

pub const SEPARATION: &str = "role-separation";

pub const ROLES: [&str; 4] = ["spec-author", "test-author", "implementer", "verifier"];

#[derive(Debug)]
pub struct Started {
    pub directory: PathBuf,
    pub start_line: String,
    pub notes: Vec<String>,
}

pub fn start(
    repo: &Repo,
    role: &str,
    spec: &SpecDir,
    base: Option<&str>,
    dir: Option<PathBuf>,
) -> Result<Started> {
    if !ROLES.contains(&role) {
        return Err(Error::new(format!(
            "unknown role {role:?}: use one of {}",
            ROLES.join(", ")
        )));
    }
    let roles = Roles::load(&repo.tooling)?;
    let base = base.map_or_else(|| git::default_base(&repo.root), str::to_owned);
    let parent = repo
        .root
        .parent()
        .map_or_else(|| repo.root.clone(), Path::to_path_buf);
    let directory = dir.unwrap_or_else(|| parent.join(format!("aperture-{role}-{}", spec.number)));
    if directory.exists() {
        return Err(Error::new(format!(
            "{} already exists; remove it or pass --dir",
            directory.display()
        )));
    }
    let mut notes = Vec::new();
    match role {
        "test-author" => {
            let reads = roles
                .role(role)
                .ok_or_else(|| Error::new("quality/roles.yaml has no test-author"))?
                .reads
                .clone();
            export(repo, &base, &reads, &directory)?;
            notes.push(format!(
                "Install the test runner there with `pnpm install --dir {}`.",
                crate::repo::ACCEPTANCE
            ));
            notes.push("Start the stack from main in a normal checkout and put an `aperture` built from main on the PATH.".to_owned());
            notes.push(format!(
                "When the session ends, copy only {} and {} back into a test/{} branch.",
                spec.tests(),
                spec.lock(),
                spec.name
            ));
        }
        "verifier" => {
            let source = git::run(&repo.root, &["remote", "get-url", "origin"]).map_or_else(
                |_| repo.root.display().to_string(),
                |url| url.trim().to_owned(),
            );
            let branch = format!("impl/{}", spec.name);
            let directory_text = directory.display().to_string();
            git::run(
                &parent,
                &["clone", "--branch", &branch, &source, &directory_text],
            )?;
            notes.push(
                "Start the stack from nothing in that directory before verifying.".to_owned(),
            );
        }
        _ => {
            let prefix = if role == "spec-author" {
                "spec"
            } else {
                "impl"
            };
            let branch = format!("{prefix}/{}", spec.name);
            let directory_text = directory.display().to_string();
            git::run(
                &repo.root,
                &["worktree", "add", &directory_text, "-b", &branch, &base],
            )?;
        }
    }
    Ok(Started {
        start_line: format!(
            "You are the `{role}` for spec `{}`. Read `AGENTS.md` and `docs/agents/{role}.md`, then do that role's work and nothing else.",
            spec.number
        ),
        directory,
        notes,
    })
}

fn export(repo: &Repo, base: &str, reads: &[String], directory: &Path) -> Result<()> {
    let globs = Globs::new(reads)?;
    let files: Vec<String> = git::run(&repo.root, &["ls-tree", "-r", "--name-only", base])?
        .lines()
        .filter(|path| globs.matches(path))
        .map(str::to_owned)
        .collect();
    if files.is_empty() {
        return Err(Error::new(format!(
            "{base} has none of the paths the role may read"
        )));
    }
    std::fs::create_dir_all(directory).map_err(|error| Error::io(directory, &error))?;
    let archive = std::env::temp_dir().join(format!("aperture-export-{}.tar", std::process::id()));
    let archive_text = archive.display().to_string();
    let mut args = vec!["archive", "--format=tar", "-o", &archive_text, base, "--"];
    args.extend(files.iter().map(String::as_str));
    git::run(&repo.root, &args)?;
    let status = Command::new("tar")
        .args(["-x", "-f", &archive_text, "-C"])
        .arg(directory)
        .status()
        .map_err(|error| Error::new(format!("cannot run tar: {error}")))?;
    let _ = std::fs::remove_file(&archive);
    if !status.success() {
        return Err(Error::new(format!(
            "tar could not unpack the export into {}",
            directory.display()
        )));
    }
    git::run(directory, &["init", "--quiet", "--initial-branch=main"])?;
    git::run(directory, &["add", "--all"])?;
    git::run(
        directory,
        &[
            "-c",
            "user.name=aperture",
            "-c",
            "user.email=aperture@localhost",
            "commit",
            "--quiet",
            "--no-verify",
            "-m",
            &format!("chore: export the test author's read paths from {base}"),
        ],
    )?;
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Spec,
    Test,
    Delivery,
    Maintenance,
}

impl Kind {
    fn of(role: &str) -> Option<Self> {
        match role {
            "spec-author" => Some(Self::Spec),
            "test-author" => Some(Self::Test),
            "implementer" | "verifier" => Some(Self::Delivery),
            "maintainer" => Some(Self::Maintenance),
            _ => None,
        }
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Spec => "spec",
            Self::Test => "test",
            Self::Delivery => "delivery",
            Self::Maintenance => "maintenance",
        })
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct RoleReport {
    pub kind: Option<Kind>,
    pub spec: Option<String>,
    pub commits: usize,
    pub findings: Vec<Finding>,
}

static VERIFIED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)last implementer commit[^0-9a-f\n]*([0-9a-f]{7,40})").unwrap()
});

pub fn check(repo: &Repo, base: Option<&str>) -> Result<RoleReport> {
    let roles = Roles::load(&repo.tooling)?;
    let merge_base = git::merge_base(&repo.root, base)?;
    let commits = git::commits(&repo.root, &format!("{merge_base}..HEAD"))?;
    let mut findings = Vec::new();
    let mut kinds: BTreeMap<Kind, Vec<&Commit>> = BTreeMap::new();
    for commit in &commits {
        match commit.trailer("Role") {
            None => findings.push(Finding::new(
                SEPARATION,
                format!(
                    "commit {} ({:?}) has no Role trailer",
                    commit.short(),
                    commit.subject
                ),
            )),
            Some(role) => match Kind::of(role) {
                Some(kind) => kinds.entry(kind).or_default().push(commit),
                None => findings.push(Finding::new(
                    SEPARATION,
                    format!("commit {} names the unknown role {role:?}", commit.short()),
                )),
            },
        }
    }
    let mixed = kinds.len() > 1;
    let claimed = match kinds.keys().copied().collect::<Vec<_>>().as_slice() {
        [] => None,
        [kind] => Some(*kind),
        many => {
            findings.push(Finding::new(
                SEPARATION,
                format!(
                    "this pull request mixes kinds: {}; open one pull request per kind",
                    many.iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            ));
            None
        }
    };
    let code = ReviewRules::load(&repo.tooling)?.anti_cheat.code_extensions;
    let paths = git::diff_paths(&repo.root, &merge_base)?;
    let named_spec = commits
        .iter()
        .filter(|commit| {
            commit
                .trailer("Role")
                .is_some_and(|role| role != "maintainer")
        })
        .find_map(|commit| commit.trailer("Spec"))
        .map(|name| {
            repo.resolve(name)
                .map_or_else(|_| name.to_owned(), |dir| dir.name)
        });
    let classified = classify(&roles, &code, named_spec.as_deref().unwrap_or("*"), &paths)?;
    let kind = match claimed {
        Some(kind) if classified.allows(kind) => Some(kind),
        Some(kind) => {
            if let Some((path, kinds)) = classified.excluding(kind) {
                findings.push(
                    Finding::new(
                        SEPARATION,
                        format!(
                            "this pull request changes {path}, which needs {}, not a {kind} pull request",
                            describe(kinds)
                        ),
                    )
                    .at(path),
                );
            }
            classified.only()
        }
        None if mixed => None,
        None => classified.only(),
    };
    let spec = if claimed == Some(Kind::Maintenance) {
        maintenance(repo, &roles, &code, &commits, &mut findings)?;
        None
    } else {
        spec_commits(repo, &roles, &commits, &mut findings)?
    };
    if let Some(spec) = &spec {
        sessions(repo, spec, &merge_base, &commits, &mut findings)?;
        if claimed == Some(Kind::Delivery) {
            delivery(repo, &roles, spec, &commits, &mut findings)?;
        }
    }
    Ok(RoleReport {
        kind,
        spec: spec.map(|spec| spec.name),
        commits: commits.len(),
        findings,
    })
}

const KINDS: [Kind; 4] = [Kind::Spec, Kind::Test, Kind::Delivery, Kind::Maintenance];

pub fn product_code(roles: &Roles, code: &[String], path: &str) -> Result<bool> {
    let extension = Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default();
    Ok(code.iter().any(|candidate| candidate == extension)
        && !Globs::new(&roles.protected_paths)?.matches(path))
}

pub fn path_kinds(
    roles: &Roles,
    code: &[String],
    spec: &str,
    path: &str,
) -> Result<BTreeSet<Kind>> {
    let may = |role: &str| -> Result<bool> {
        roles.role(role).map_or(Ok(false), |definition| {
            roles.may_write(definition, spec, path)
        })
    };
    let mut kinds = BTreeSet::new();
    if may("spec-author")? {
        kinds.insert(Kind::Spec);
    }
    if may("test-author")? {
        kinds.insert(Kind::Test);
    }
    if may("implementer")?
        || may("verifier")?
        || bootstrap_paths("implementer", spec)?.matches(path)
    {
        kinds.insert(Kind::Delivery);
    }
    if may("maintainer")? && !product_code(roles, code, path)? {
        kinds.insert(Kind::Maintenance);
    }
    Ok(kinds)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Classified {
    allowed: BTreeSet<Kind>,
    excluded_by: BTreeMap<Kind, (String, BTreeSet<Kind>)>,
}

impl Classified {
    pub fn allows(&self, kind: Kind) -> bool {
        self.allowed.contains(&kind)
    }

    pub fn only(&self) -> Option<Kind> {
        match self.allowed.iter().collect::<Vec<_>>().as_slice() {
            [kind] => Some(**kind),
            _ => None,
        }
    }

    pub fn excluding(&self, kind: Kind) -> Option<(&str, &BTreeSet<Kind>)> {
        self.excluded_by
            .get(&kind)
            .map(|(path, kinds)| (path.as_str(), kinds))
    }
}

pub fn classify(
    roles: &Roles,
    code: &[String],
    spec: &str,
    paths: &[String],
) -> Result<Classified> {
    let mut allowed: BTreeSet<Kind> = KINDS.into_iter().collect();
    let mut excluded_by = BTreeMap::new();
    for path in paths {
        let kinds = path_kinds(roles, code, spec, path)?;
        for kind in KINDS {
            if !kinds.contains(&kind) && allowed.remove(&kind) {
                excluded_by.insert(kind, (path.clone(), kinds.clone()));
            }
        }
    }
    Ok(Classified {
        allowed,
        excluded_by,
    })
}

fn describe(kinds: &BTreeSet<Kind>) -> String {
    if kinds.is_empty() {
        return "a change no role may make".to_owned();
    }
    let names: Vec<String> = kinds.iter().map(ToString::to_string).collect();
    format!("a {} pull request", names.join(" or "))
}

fn maintenance(
    repo: &Repo,
    roles: &Roles,
    code: &[String],
    commits: &[Commit],
    findings: &mut Vec<Finding>,
) -> Result<()> {
    let maintainer = roles
        .role("maintainer")
        .ok_or_else(|| Error::new("quality/roles.yaml has no maintainer"))?;
    for commit in commits {
        if let Some(spec) = commit.trailer("Spec") {
            findings.push(Finding::new(
                SEPARATION,
                format!(
                    "commit {} is a maintenance commit but names spec {spec:?}",
                    commit.short()
                ),
            ));
        }
        for path in git::changed_paths(&repo.root, &commit.sha)? {
            let product = product_code(roles, code, &path)?;
            if roles.may_write(maintainer, "*", &path)? && !product {
                continue;
            }
            let needs = if product {
                "a spec pull request and a delivery pull request, because product code can change what a scenario asserts"
            } else if path.ends_with("/spec.md") || path.ends_with("/plan.md") {
                "a spec pull request"
            } else if path.starts_with("tests/acceptance/") || path.ends_with("/acceptance.lock") {
                "a test pull request"
            } else if path.ends_with("/verification.md") || path.starts_with("tests/verifier/") {
                "a delivery pull request"
            } else {
                "a spec pull request, because it can change what a scenario asserts"
            };
            findings.push(
                Finding::new(
                    SEPARATION,
                    format!("commit {} changes {path} in a maintenance pull request; the change needs {needs}", commit.short()),
                )
                .at(path),
            );
        }
    }
    Ok(())
}

fn spec_commits(
    repo: &Repo,
    roles: &Roles,
    commits: &[Commit],
    findings: &mut Vec<Finding>,
) -> Result<Option<SpecDir>> {
    let mut votes: Vec<(String, usize)> = Vec::new();
    for commit in commits {
        if let Some(spec) = commit.trailer("Spec") {
            match votes.iter_mut().find(|(name, _)| name == spec) {
                Some((_, count)) => *count += 1,
                None => votes.push((spec.to_owned(), 1)),
            }
        }
    }
    let Some(top) = votes.iter().map(|(_, count)| *count).max() else {
        for commit in commits
            .iter()
            .filter(|commit| commit.trailer("Role").is_some())
        {
            findings.push(Finding::new(
                SEPARATION,
                format!("commit {} has no Spec trailer", commit.short()),
            ));
        }
        return Ok(None);
    };
    let name = votes
        .iter()
        .find(|(_, count)| *count == top)
        .map(|(name, _)| name.clone())
        .unwrap_or_default();
    let spec = repo.resolve(&name).ok();
    let canonical = |reference: &str| {
        repo.resolve(reference)
            .map_or_else(|_| reference.to_owned(), |dir| dir.name)
    };
    let wanted = canonical(&name);
    for commit in commits {
        let Some(role) = commit.trailer("Role") else {
            continue;
        };
        if role == "maintainer" {
            continue;
        }
        match commit.trailer("Spec") {
            None => findings.push(Finding::new(
                SEPARATION,
                format!("commit {} has no Spec trailer", commit.short()),
            )),
            Some(other) if canonical(other) != wanted => findings.push(Finding::new(
                SEPARATION,
                format!(
                    "commit {} names spec {other:?}, but this pull request is for spec {name:?}",
                    commit.short()
                ),
            )),
            Some(_) => {}
        }
        for key in roles
            .commit_trailers
            .required
            .iter()
            .filter(|key| *key != "Role" && *key != "Spec")
        {
            if commit.trailer(key).is_none() {
                findings.push(Finding::new(
                    SEPARATION,
                    format!("commit {} has no {key} trailer", commit.short()),
                ));
            }
        }
        let Some(definition) = roles.role(role) else {
            continue;
        };
        let exempt = bootstrap_paths(role, &wanted)?;
        for path in git::changed_paths(&repo.root, &commit.sha)? {
            if !roles.may_write(definition, &wanted, &path)? && !exempt.matches(&path) {
                findings.push(
                    Finding::new(
                        SEPARATION,
                        format!("commit {} by the {role} changes {path}, which the {role} may not write", commit.short()),
                    )
                    .at(path),
                );
            }
        }
    }
    if spec.is_none() {
        findings.push(Finding::new(
            SEPARATION,
            format!("the commits name spec {name:?}, and no such spec exists"),
        ));
    }
    Ok(spec)
}

pub const BOOTSTRAP_SPECS: [&str; 2] = ["000-boot", "001-delivery-tooling"];

const BOOTSTRAP_PATHS: [&str; 7] = [
    ".github/**",
    "quality/thresholds.yaml",
    "quality/dependencies.yaml",
    "quality/review-rules.yaml",
    "tools/delivery/**",
    "tests/acceptance/**",
    "specs/{spec}/acceptance.lock",
];

fn bootstrap_paths(role: &str, spec: &str) -> Result<Globs> {
    let exempt = role == "implementer" && BOOTSTRAP_SPECS.contains(&spec);
    let paths: Vec<String> = if exempt {
        BOOTSTRAP_PATHS
            .iter()
            .map(|path| path.replace("{spec}", spec))
            .collect()
    } else {
        Vec::new()
    };
    Globs::new(&paths)
}

fn sessions(
    repo: &Repo,
    spec: &SpecDir,
    merge_base: &str,
    commits: &[Commit],
    findings: &mut Vec<Finding>,
) -> Result<()> {
    let history = git::commits(&repo.root, merge_base)?;
    let mut by_session: BTreeMap<&str, Vec<(&str, &Commit)>> = BTreeMap::new();
    let same_spec = |commit: &Commit| {
        commit.trailer("Spec").is_some_and(|name| {
            spec.matches(name) || repo.resolve(name).is_ok_and(|dir| dir == *spec)
        })
    };
    for commit in history
        .iter()
        .filter(|commit| same_spec(commit))
        .chain(commits.iter())
    {
        if let (Some(session), Some(role)) = (commit.trailer("Session"), commit.trailer("Role")) {
            by_session.entry(session).or_default().push((role, commit));
        }
    }
    for (session, entries) in by_session {
        let distinct: BTreeSet<&str> = entries.iter().map(|(role, _)| *role).collect();
        if distinct.len() > 1 {
            findings.push(Finding::new(
                SEPARATION,
                format!(
                    "the session {session:?} is shared by two roles: {}",
                    entries
                        .iter()
                        .map(|(role, commit)| format!("{} ({role})", commit.short()))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            ));
        }
    }
    Ok(())
}

fn delivery(
    repo: &Repo,
    roles: &Roles,
    spec: &SpecDir,
    commits: &[Commit],
    findings: &mut Vec<Finding>,
) -> Result<()> {
    let implementers: Vec<&Commit> = commits
        .iter()
        .filter(|commit| commit.trailer("Role") == Some("implementer"))
        .collect();
    let verifiers: Vec<&Commit> = commits
        .iter()
        .filter(|commit| commit.trailer("Role") == Some("verifier"))
        .collect();
    if let Some(last) = implementers.last() {
        if verifiers.is_empty() {
            findings.push(Finding::new(
                SEPARATION,
                format!("the delivery has no verifier commit; the last implementer commit {} is unverified", last.short()),
            ));
        }
        let path = repo.path(&spec.verification());
        let named = path
            .is_file()
            .then(|| crate::error::read(&path))
            .transpose()?
            .and_then(|text| {
                VERIFIED
                    .captures(&text)
                    .map(|captures| captures[1].to_owned())
            });
        match named {
            Some(sha) if last.sha.starts_with(&sha) => {}
            Some(sha) => findings.push(
                Finding::new(
                    SEPARATION,
                    format!(
                        "the last implementer commit {} is unverified: verification.md names {sha}",
                        last.short()
                    ),
                )
                .at(spec.verification()),
            ),
            None => findings.push(
                Finding::new(
                    SEPARATION,
                    format!(
                        "the last implementer commit {} is unverified: verification.md does not name it as the last implementer commit verified",
                        last.short()
                    ),
                )
                .at(spec.verification()),
            ),
        }
    }
    if SpecDoc::load(repo, spec)?.tier == Some(2) {
        let mut implementer_families = Vec::new();
        for commit in &implementers {
            if let Some((family, _)) = family(roles, commit, findings)? {
                implementer_families.push((family, *commit));
            }
        }
        for verifier in &verifiers {
            let Some((family, model)) = family(roles, verifier, findings)? else {
                continue;
            };
            if let Some((_, implementer)) = implementer_families.iter().find(|(f, _)| *f == family)
            {
                findings.push(Finding::new(
                    SEPARATION,
                    format!(
                        "spec {} is Tier 2, and its verifier commit {} ({model}) and implementer commit {} share the model family {family:?}",
                        spec.name,
                        verifier.short(),
                        implementer.short()
                    ),
                ));
            }
        }
    }
    Ok(())
}

fn family(
    roles: &Roles,
    commit: &Commit,
    findings: &mut Vec<Finding>,
) -> Result<Option<(String, String)>> {
    let Some(model) = commit.trailer("Model") else {
        return Ok(None);
    };
    if let Some(family) = roles.family(model)? {
        return Ok(Some((family, model.to_owned())));
    }
    findings.push(Finding::new(
        SEPARATION,
        format!(
            "commit {} names the model {model:?}, which has no family; add it to model_families in quality/roles.yaml",
            commit.short()
        ),
    ));
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_two_bootstrap_specs_let_the_implementer_write_protected_files() {
        let exempt = bootstrap_paths("implementer", "001-delivery-tooling").unwrap();
        assert!(exempt.matches("quality/review-rules.yaml"));
        assert!(exempt.matches("specs/001-delivery-tooling/acceptance.lock"));
        assert!(!exempt.matches("quality/roles.yaml"));
        assert!(!exempt.matches("specs/001-delivery-tooling/verification.md"));
        for (role, spec) in [
            ("implementer", "001-good"),
            ("implementer", "002-sign-in"),
            ("verifier", "000-boot"),
        ] {
            assert!(
                !bootstrap_paths(role, spec)
                    .unwrap()
                    .matches("tools/delivery/src/lib.rs"),
                "{role} {spec}"
            );
        }
    }

    const ROLES_YAML: &str = r"
protected_paths: [AGENTS.md, .github/**, quality/**, tools/delivery/**, tests/acceptance/**, specs/*/acceptance.lock]
roles:
  spec-author:
    reads: ['**']
    writes: ['specs/{spec}/spec.md', 'specs/{spec}/plan.md', docs/glossary.md, openapi/**]
  test-author:
    reads: ['**']
    writes: ['tests/acceptance/{spec}/**', 'specs/{spec}/acceptance.lock']
  implementer:
    reads: ['**']
    writes: ['**']
    never_writes: [protected_paths, specs/*/spec.md, specs/*/plan.md, specs/*/verification.md, openapi/**]
  verifier:
    reads: ['**']
    writes: ['specs/{spec}/verification.md', 'tests/verifier/{spec}/**']
  maintainer:
    reads: ['**']
    writes: ['**']
    never_writes: [specs/*/spec.md, specs/*/acceptance.lock, specs/*/verification.md, tests/acceptance/**, openapi/**]
commit_trailers:
  required: [Spec, Role, Session, Agent, Model]
  maintenance_required: [Role]
";

    fn roles() -> Roles {
        crate::yaml::parse(ROLES_YAML).unwrap()
    }

    fn code() -> Vec<String> {
        vec!["rs".into(), "ts".into()]
    }

    fn kinds(spec: &str, path: &str) -> Vec<Kind> {
        path_kinds(&roles(), &code(), spec, path)
            .unwrap()
            .into_iter()
            .collect()
    }

    #[test]
    fn product_code_is_code_outside_the_protected_paths() {
        let roles = roles();
        assert!(product_code(&roles, &code(), "services/greeter/src/domain/greeting.rs").unwrap());
        assert!(product_code(&roles, &code(), "apps/web/src/page.ts").unwrap());
        assert!(!product_code(&roles, &code(), "tools/delivery/src/role.rs").unwrap());
        assert!(!product_code(&roles, &code(), "README.md").unwrap());
        assert!(!product_code(&roles, &code(), "deploy/compose/compose.yaml").unwrap());
    }

    #[test]
    fn each_path_admits_the_kinds_whose_roles_may_write_it() {
        assert_eq!(kinds("*", "README.md"), [Kind::Delivery, Kind::Maintenance]);
        assert_eq!(
            kinds("001-good", "services/greeter/src/domain/greeting.rs"),
            [Kind::Delivery]
        );
        assert_eq!(kinds("*", "specs/001-good/spec.md"), [Kind::Spec]);
        assert_eq!(
            kinds("001-good", "tests/acceptance/001-good/ac-1.spec.ts"),
            [Kind::Test]
        );
        assert_eq!(kinds("*", "quality/thresholds.yaml"), [Kind::Maintenance]);
        assert_eq!(
            kinds("001-good", "specs/001-good/verification.md"),
            [Kind::Delivery]
        );
    }

    #[test]
    fn product_code_makes_a_pull_request_a_delivery_whatever_its_trailers_say() {
        let paths = vec![
            "README.md".to_owned(),
            "services/greeter/src/domain/greeting.rs".to_owned(),
        ];
        let classified = classify(&roles(), &code(), "*", &paths).unwrap();
        assert!(!classified.allows(Kind::Maintenance));
        assert_eq!(classified.only(), Some(Kind::Delivery));
        let (path, admitted) = classified.excluding(Kind::Maintenance).unwrap();
        assert_eq!(path, "services/greeter/src/domain/greeting.rs");
        assert_eq!(describe(admitted), "a delivery pull request");
    }

    #[test]
    fn a_readme_alone_leaves_the_kind_to_the_trailers() {
        let classified = classify(&roles(), &code(), "*", &["README.md".to_owned()]).unwrap();
        assert!(classified.allows(Kind::Maintenance));
        assert!(classified.allows(Kind::Delivery));
        assert_eq!(classified.only(), None);
    }

    #[test]
    fn paths_of_two_kinds_admit_no_kind() {
        let paths = vec![
            "specs/001-good/spec.md".to_owned(),
            "services/greeter/src/domain/greeting.rs".to_owned(),
        ];
        let classified = classify(&roles(), &code(), "001-good", &paths).unwrap();
        assert_eq!(classified.only(), None);
        assert!(KINDS.iter().all(|kind| !classified.allows(*kind)));
    }

    #[test]
    fn kinds_follow_the_role() {
        assert_eq!(Kind::of("verifier"), Some(Kind::Delivery));
        assert_eq!(Kind::of("maintainer"), Some(Kind::Maintenance));
        assert_eq!(Kind::of("reviewer"), None);
    }
}
