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
use crate::lock;
use crate::repo::{self, IsolatedMetadata, IsolatedProduct, Repo, SpecDir};
use crate::rules::{Globs, ReviewRules, Roles};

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
    product: Option<&Path>,
) -> Result<Started> {
    if !ROLES.contains(&role) {
        return Err(Error::new(format!(
            "unknown role {role:?}: use one of {}",
            ROLES.join(", ")
        )));
    }
    if role != "test-author" && product.is_some() {
        return Err(Error::new("--product is only used with role `test-author`"));
    }
    if let Some(source) = product {
        let meta = std::fs::metadata(source).map_err(|error| Error::io(source, &error))?;
        if !meta.is_file() {
            return Err(Error::new(format!(
                "--product {} must be an executable file",
                source.display()
            )));
        }
        if !repo::is_executable(&meta) {
            return Err(Error::new(format!(
                "--product {} is not executable",
                source.display()
            )));
        }
    }
    let roles = Roles::load(&repo.tooling)?;
    let base = base.map_or_else(|| git::default_base(&repo.root), str::to_owned);
    let parent = repo
        .root
        .parent()
        .map_or_else(|| repo.root.clone(), Path::to_path_buf);
    let directory = match dir {
        Some(path) if path.is_relative() => {
            std::env::current_dir().map_or_else(|_| repo.root.join(&path), |cwd| cwd.join(&path))
        }
        Some(path) => path,
        None => parent.join(format!("aperture-{role}-{}", spec.number)),
    };
    if directory.exists() {
        return Err(Error::new(format!(
            "{} already exists; remove it or pass --dir",
            directory.display()
        )));
    }
    let mut notes = Vec::new();
    match role {
        "test-author" => {
            let resolved_base = git::resolve(&repo.root, &base)?;
            let reads = roles
                .role(role)
                .ok_or_else(|| Error::new("quality/roles.yaml has no test-author"))?
                .reads
                .clone();
            let mut cleanup = DirCleanup::create(&directory)?;
            let pinned = export(repo, spec, &resolved_base, &reads, &directory, product)?;
            let metadata = IsolatedMetadata {
                version: 1,
                role: role.to_owned(),
                spec: spec.name.clone(),
                base: resolved_base.clone(),
                product: pinned.clone(),
            };
            metadata.write(&directory)?;
            cleanup.disarm();
            notes.push(format!(
                "Install the test runner there with `pnpm install --dir {} --ignore-scripts --ignore-pnpmfile`.",
                repo::ACCEPTANCE
            ));
            match pinned {
                Some(product) => {
                    notes.push(format!(
                        "Pinned product binary at {} for base {} (sha256 {}).",
                        product.path, resolved_base, product.sha256
                    ));
                    notes.push(format!(
                        "Start the stack from {resolved_base} in a separate checkout if the tests need it, then run `aperture dev spec check {}` and `aperture dev spec lock {}` in the exported directory.",
                        spec.name, spec.name
                    ));
                }
                None => {
                    notes.push(format!(
                        "No pinned product binary was supplied for base {resolved_base}; `aperture dev spec check {}` works here, and `aperture dev spec lock {}` requires re-preparing with `--product <path>` built from {resolved_base}.",
                        spec.name, spec.name
                    ));
                }
            }
            notes.push(format!(
                "When the session ends, copy only {} and {} back into a test/{} branch and verify with `aperture dev spec lock {} --check --base {resolved_base}` in a full checkout.",
                spec.tests(),
                spec.lock(),
                spec.name,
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

struct DirCleanup<'a> {
    path: &'a Path,
    armed: bool,
}

impl<'a> DirCleanup<'a> {
    fn create(path: &'a Path) -> Result<Self> {
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent).map_err(|error| Error::io(parent, &error))?;
        }
        match std::fs::create_dir(path) {
            Ok(()) => Ok(Self { path, armed: true }),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => Err(Error::new(
                format!("{} already exists; remove it or pass --dir", path.display()),
            )),
            Err(error) => Err(Error::io(path, &error)),
        }
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for DirCleanup<'_> {
    fn drop(&mut self) {
        if self.armed {
            let _ = std::fs::remove_dir_all(self.path);
        }
    }
}

struct ExportArchive {
    _dir: tempfile::TempDir,
    path: PathBuf,
}

impl ExportArchive {
    fn new() -> Result<Self> {
        let dir = tempfile::Builder::new()
            .prefix("aperture-export-")
            .tempdir()
            .map_err(|error| Error::io(&std::env::temp_dir(), &error))?;
        let path = dir.path().join("export.tar");
        Ok(Self { _dir: dir, path })
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

fn export(
    repo: &Repo,
    spec: &SpecDir,
    base: &str,
    reads: &[String],
    directory: &Path,
    product: Option<&Path>,
) -> Result<Option<IsolatedProduct>> {
    let globs = Globs::new(reads)?;
    let files: Vec<String> = git::tree_paths(&repo.root, base)?
        .into_iter()
        .filter(|path| globs.matches(path))
        .collect();
    if files.is_empty() {
        return Err(Error::new(format!(
            "{base} has none of the paths the role may read"
        )));
    }
    if !files.iter().any(|path| path == &spec.spec()) {
        return Err(Error::new(format!(
            "{base} does not contain {} for spec {}",
            spec.spec(),
            spec.name
        )));
    }
    let archive = ExportArchive::new()?;
    let archive_text = archive.path().display().to_string();
    let mut args = vec![
        "--literal-pathspecs",
        "archive",
        "--format=tar",
        "-o",
        &archive_text,
        base,
        "--",
    ];
    args.extend(files.iter().map(String::as_str));
    git::run(&repo.root, &args)?;
    let status = Command::new("tar")
        .args(["-x", "-f", &archive_text, "-C"])
        .arg(directory)
        .status()
        .map_err(|error| Error::new(format!("cannot run tar: {error}")))?;
    if !status.success() {
        return Err(Error::new(format!(
            "tar could not unpack the export into {}",
            directory.display()
        )));
    }
    if !directory.join(spec.spec()).is_file() {
        return Err(Error::new(format!(
            "export from {base} did not include {} for spec {}",
            spec.spec(),
            spec.name
        )));
    }
    git::run(directory, &["init", "--quiet", "--initial-branch=main"])?;
    let pinned = product
        .map(|source| pin_product(source, directory))
        .transpose()?;
    let product_sha = pinned
        .as_ref()
        .map_or("none", |pinned| pinned.sha256.as_str());
    let message = format!(
        "chore: export the test author's read paths from {base}\n\nSpec: {}\nBase: {base}\nProduct-Sha256: {product_sha}",
        spec.name
    );
    git::run(directory, &["add", "--all"])?;
    git::run(directory, &export_commit_args(&message))?;
    Ok(pinned)
}

fn export_commit_args(message: &str) -> [&str; 11] {
    [
        "-c",
        "user.name=aperture",
        "-c",
        "user.email=aperture@localhost",
        "-c",
        "commit.gpgsign=false",
        "commit",
        "--quiet",
        "--no-verify",
        "-m",
        message,
    ]
}

fn pin_product(source: &Path, directory: &Path) -> Result<IsolatedProduct> {
    let destination = directory.join(repo::ISOLATED_PRODUCT);
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent).map_err(|error| Error::io(parent, &error))?;
    }
    std::fs::copy(source, &destination).map_err(|error| Error::io(&destination, &error))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&destination, std::fs::Permissions::from_mode(0o755))
            .map_err(|error| Error::io(&destination, &error))?;
    }
    let sha256 = lock::sha256(&destination)?;
    Ok(IsolatedProduct {
        path: repo::ISOLATED_PRODUCT.to_owned(),
        sha256,
    })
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

static VERIFIED_LABEL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:^|\.[ \t]+)last implementer commit(?: verified)?:[ \t]*").unwrap()
});

static VERIFIED_SHA: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:`([0-9a-f]{7,40})`|([0-9a-f]{7,40}))(?:[ \t]+\(verified\))?\.?[ \t]*$")
        .unwrap()
});

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum VerifiedCommit {
    Named(String),
    Malformed(String),
    Ambiguous(Vec<String>),
    Missing,
}

fn strip_html_comments(lines: &[impl AsRef<str>]) -> Vec<String> {
    let mut out = Vec::with_capacity(lines.len());
    let mut in_comment = false;
    for line in lines {
        let line = line.as_ref();
        let mut cleaned = String::with_capacity(line.len());
        let bytes = line.as_bytes();
        let mut i = 0;
        let mut code_ticks = 0usize;
        while i < bytes.len() {
            if in_comment {
                if line[i..].starts_with("-->") {
                    in_comment = false;
                    i += 3;
                } else {
                    let ch = line[i..].chars().next().unwrap();
                    i += ch.len_utf8();
                }
            } else if bytes[i] == b'`' {
                let start = i;
                while i < bytes.len() && bytes[i] == b'`' {
                    i += 1;
                }
                let run = i - start;
                if code_ticks == 0 {
                    if line[i..].contains(&line[start..i]) {
                        code_ticks = run;
                    }
                } else if code_ticks == run {
                    code_ticks = 0;
                }
                cleaned.push_str(&line[start..i]);
            } else if code_ticks == 0 && line[i..].starts_with("<!--") {
                in_comment = true;
                i += 4;
            } else {
                let ch = line[i..].chars().next().unwrap();
                cleaned.push(ch);
                i += ch.len_utf8();
            }
        }
        out.push(cleaned);
    }
    out
}

pub(crate) fn verified_commit(text: &str) -> VerifiedCommit {
    let mut named = Vec::new();
    let mut malformed = None;
    let lines = crate::markdown::non_code_lines(text);
    for cleaned in strip_html_comments(&lines) {
        let line = cleaned.trim();
        for matched in VERIFIED_LABEL.find_iter(line) {
            let rest = &line[matched.end()..];
            match VERIFIED_SHA.captures(rest).and_then(|captures| {
                captures
                    .get(1)
                    .or_else(|| captures.get(2))
                    .map(|sha| sha.as_str().to_ascii_lowercase())
            }) {
                Some(sha) => named.push(sha),
                None => {
                    malformed.get_or_insert_with(|| rest.trim().to_owned());
                }
            }
        }
    }
    if let Some(bad) = malformed {
        return VerifiedCommit::Malformed(bad);
    }
    match named.as_slice() {
        [] => VerifiedCommit::Missing,
        [sha] => VerifiedCommit::Named(sha.clone()),
        _ => VerifiedCommit::Ambiguous(named),
    }
}

fn check_verified_commit(
    spec: &SpecDir,
    last: &Commit,
    text: Option<&str>,
    findings: &mut Vec<Finding>,
) {
    let reason = match text.map_or(VerifiedCommit::Missing, verified_commit) {
        VerifiedCommit::Named(sha) if last.sha.to_ascii_lowercase().starts_with(&sha) => return,
        VerifiedCommit::Named(sha) => format!("verification.md names {sha}"),
        VerifiedCommit::Malformed(value) if value.is_empty() => {
            "verification.md has no commit SHA after its last implementer commit label".to_owned()
        }
        VerifiedCommit::Malformed(value) => {
            format!("verification.md names a malformed last implementer commit {value:?}")
        }
        VerifiedCommit::Ambiguous(shas) => format!(
            "verification.md names multiple last implementer commits ({})",
            shas.join(", ")
        ),
        VerifiedCommit::Missing => {
            "verification.md does not name it as the last implementer commit verified".to_owned()
        }
    };
    findings.push(
        Finding::new(
            SEPARATION,
            format!(
                "the last implementer commit {} is unverified: {reason}",
                last.short()
            ),
        )
        .at(spec.verification()),
    );
}

fn committed_tier(text: &str) -> Option<u8> {
    crate::markdown::section(text, "Risk tier")
        .and_then(|section| crate::spec::parse_tier(&section.body))
}

fn resolve_spec(specs: &[SpecDir], reference: &str) -> Option<SpecDir> {
    let reference = reference.trim();
    let found: Vec<&SpecDir> = specs
        .iter()
        .filter(|spec| spec.matches(reference))
        .collect();
    match found.as_slice() {
        [spec] => Some((*spec).clone()),
        _ => None,
    }
}

fn load_policy(repo: &Repo, merge_base: &str) -> Result<(Roles, ReviewRules)> {
    if repo.tooling != repo.root {
        return Ok((
            Roles::load(&repo.tooling)?,
            ReviewRules::load(&repo.tooling)?,
        ));
    }
    let short_base = &merge_base[..merge_base.len().min(12)];
    let roles = match git::show_file(&repo.root, merge_base, crate::rules::ROLES)? {
        Some(text) => crate::yaml::parse(&text).map_err(|error| {
            Error::new(format!(
                "{} at merge base {short_base}: {error}",
                crate::rules::ROLES
            ))
        })?,
        None => Roles::load(&repo.tooling)?,
    };
    let review = match git::show_file(&repo.root, merge_base, crate::rules::REVIEW_RULES)? {
        Some(text) => crate::yaml::parse(&text).map_err(|error| {
            Error::new(format!(
                "{} at merge base {short_base}: {error}",
                crate::rules::REVIEW_RULES
            ))
        })?,
        None => ReviewRules::load(&repo.tooling)?,
    };
    Ok((roles, review))
}

pub fn check(repo: &Repo, base: Option<&str>) -> Result<RoleReport> {
    let head = git::resolve(&repo.root, "HEAD")?;
    let merge_base = git::merge_base_between(&repo.root, &head, base)?;
    let (roles, review) = load_policy(repo, &merge_base)?;
    let commits = git::commits(&repo.root, &format!("{merge_base}..{head}"))?;
    let committed_specs = git::specs_at(&repo.root, &head)?;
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
    let code = review.anti_cheat.code_extensions;
    let paths = git::diff_paths_between(&repo.root, &merge_base, &head)?;
    let named_spec = commits
        .iter()
        .filter(|commit| {
            commit
                .trailer("Role")
                .is_some_and(|role| role != "maintainer")
        })
        .find_map(|commit| commit.trailer("Spec"))
        .map(|name| {
            resolve_spec(&committed_specs, name).map_or_else(|| name.to_owned(), |dir| dir.name)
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
        spec_commits(repo, &roles, &committed_specs, &commits, &mut findings)?
    };
    if let Some(spec) = &spec {
        sessions(
            repo,
            spec,
            &committed_specs,
            &merge_base,
            &commits,
            &mut findings,
        )?;
        if claimed == Some(Kind::Test) && !git::file_exists(&repo.root, &head, &spec.lock()) {
            findings.push(
                Finding::new(
                    SEPARATION,
                    format!(
                        "this test pull request for spec {} has no {}; prove the tests RED and commit the lock",
                        spec.name,
                        spec.lock()
                    ),
                )
                .at(spec.lock()),
            );
        }
        if claimed == Some(Kind::Delivery) {
            delivery(repo, &roles, spec, &head, &commits, &mut findings)?;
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
    committed_specs: &[SpecDir],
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
    let spec = resolve_spec(committed_specs, &name);
    let canonical = |reference: &str| {
        resolve_spec(committed_specs, reference)
            .map_or_else(|| reference.to_owned(), |dir| dir.name)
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

const BOOTSTRAP_PATHS: [&str; 13] = [
    ".github/**",
    "quality/thresholds.yaml",
    "quality/dependencies.yaml",
    "quality/review-rules.yaml",
    "tools/delivery/**",
    "tests/acceptance/{spec}/**",
    "tests/acceptance/_harness/**",
    "tests/acceptance/BUILD.bazel",
    "tests/acceptance/package.json",
    "tests/acceptance/pnpm-lock.yaml",
    "tests/acceptance/playwright.config.ts",
    "tests/acceptance/tsconfig.json",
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
    committed_specs: &[SpecDir],
    merge_base: &str,
    commits: &[Commit],
    findings: &mut Vec<Finding>,
) -> Result<()> {
    let history = git::commits(&repo.root, merge_base)?;
    let mut by_session: BTreeMap<&str, Vec<(&str, &Commit)>> = BTreeMap::new();
    let same_spec = |commit: &Commit| {
        commit.trailer("Spec").is_some_and(|name| {
            spec.matches(name)
                || resolve_spec(committed_specs, name).is_some_and(|dir| dir == *spec)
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
    head: &str,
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
        let text = git::show_file(&repo.root, head, &spec.verification())?;
        check_verified_commit(spec, last, text.as_deref(), findings);
    }
    let spec_text = git::show_file(&repo.root, head, &spec.spec())?.ok_or_else(|| {
        Error::new(format!(
            "{} is missing at commit {}",
            spec.spec(),
            &head[..head.len().min(12)]
        ))
    })?;
    if committed_tier(&spec_text) == Some(2) {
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

    #[test]
    fn verified_commit_matches_documented_formats_and_skips_fences_and_prose() {
        const FULL: &str = "36dfe3d4fc9c17acb97c9bb6bfff291def2240bb";
        const SHORT: &str = "0123456789ab";
        for (input, expected) in [
            (
                "Last implementer commit verified: `36dfe3d4fc9c17acb97c9bb6bfff291def2240bb`",
                VerifiedCommit::Named(FULL.into()),
            ),
            (
                "Last implementer commit: `36dfe3d4fc9c17acb97c9bb6bfff291def2240bb`",
                VerifiedCommit::Named(FULL.into()),
            ),
            (
                "Last implementer commit: 36dfe3d4fc9c17acb97c9bb6bfff291def2240bb (verified).",
                VerifiedCommit::Named(FULL.into()),
            ),
            (
                "Last implementer commit: `36dfe3d4fc9c17acb97c9bb6bfff291def2240bb` (verified).",
                VerifiedCommit::Named(FULL.into()),
            ),
            (
                "Verdict: pass. Last implementer commit verified: `0123456789ab`.",
                VerifiedCommit::Named(SHORT.into()),
            ),
            (
                "Last implementer commit verified: `0123456789AB`",
                VerifiedCommit::Named(SHORT.into()),
            ),
            (
                "Last implementer commit verified: `36dfe3d4fc9c17acb97c9bb6bfff291def2240bb`\n\nHead verified: `eccf9f2`. It adds, after the last implementer commit, a merge (`d7248e4`).",
                VerifiedCommit::Named(FULL.into()),
            ),
            (
                "````markdown\n```text\nLast implementer commit verified: `1111111`\n```\n````\nLast implementer commit verified: `0123456789ab`.",
                VerifiedCommit::Named(SHORT.into()),
            ),
            (
                "Head verified: `eccf9f2`. It adds, after the last implementer commit, a merge (`d7248e4`).",
                VerifiedCommit::Missing,
            ),
            (
                "Previous last implementer commit: `0123456789ab`",
                VerifiedCommit::Missing,
            ),
            (
                "**Last implementer commit verified:** `0123456789ab`",
                VerifiedCommit::Missing,
            ),
            (
                "| Last implementer commit verified | `0123456789ab` |",
                VerifiedCommit::Missing,
            ),
            (
                "```markdown\nLast implementer commit verified: `0123456789ab`\n```",
                VerifiedCommit::Missing,
            ),
            (
                "````markdown\n```\nLast implementer commit verified: `0123456789ab`\n```\n````",
                VerifiedCommit::Missing,
            ),
            (
                "~~~~\n~~~\nLast implementer commit verified: `0123456789ab`\n~~~~",
                VerifiedCommit::Missing,
            ),
            (
                "~~~`markdown`\nLast implementer commit verified: `0123456789ab`\n~~~",
                VerifiedCommit::Missing,
            ),
            (
                "Last implementer commit verified: `1111111`\nLast implementer commit verified: `0123456789ab`",
                VerifiedCommit::Ambiguous(vec!["1111111".into(), SHORT.into()]),
            ),
            (
                "Last implementer commit: `0123456789ab`\nLast implementer commit verified: `0123456789ab`",
                VerifiedCommit::Ambiguous(vec![SHORT.into(), SHORT.into()]),
            ),
        ] {
            assert_eq!(verified_commit(input), expected, "input: {input}");
        }

        for bad in [
            "Last implementer commit verified:",
            "Last implementer commit verified: `abc123`",
            "Last implementer commit verified: `36dfe3d4fc9c17acb97c9bb6bfff291def2240bb0`",
            "Last implementer commit verified: `0123456g`",
            "Last implementer commit verified: 0123456-dirty",
            "Last implementer commit verified: pending (previous `0123456789ab`)",
            "Last implementer commit verified: `0123456789ab` (unverified).",
            "Last implementer commit verified: `0123456789ab` and `1111111`",
            "Last implementer commit verified: [`0123456789ab`](https://example.test/0123456789ab)",
            "Last implementer commit verified: pending\nLast implementer commit verified: `0123456789ab`",
        ] {
            assert!(
                matches!(verified_commit(bad), VerifiedCommit::Malformed(_)),
                "expected Malformed for {bad:?}, got {:?}",
                verified_commit(bad)
            );
        }
    }

    #[test]
    fn check_verified_commit_distinguishes_matching_stale_missing_malformed_and_ambiguous() {
        let spec = SpecDir::parse("001-delivery-tooling").unwrap();
        let last = Commit {
            sha: "36dfe3d4fc9c17acb97c9bb6bfff291def2240bb".into(),
            subject: "feat: implement delivery".into(),
            trailers: Vec::new(),
        };
        for (doc, expected_fragment) in [
            (
                Some("Last implementer commit verified: `36dfe3d4fc9c`."),
                None,
            ),
            (
                Some("Last implementer commit: `36dfe3d4fc9c17acb97c9bb6bfff291def2240bb`"),
                None,
            ),
            (
                Some("Last implementer commit verified: `0123456789ab`."),
                Some("is unverified: verification.md names 0123456789ab"),
            ),
            (
                None,
                Some("does not name it as the last implementer commit verified"),
            ),
            (
                Some(
                    "Last implementer commit verified: `36dfe3d4fc9c17acb97c9bb6bfff291def2240bb0`",
                ),
                Some("malformed"),
            ),
            (
                Some("Last implementer commit verified:"),
                Some("has no commit SHA"),
            ),
            (
                Some(
                    "Last implementer commit verified: `0123456789ab`\nLast implementer commit verified: `36dfe3d4fc9c`",
                ),
                Some("multiple"),
            ),
        ] {
            let mut findings = Vec::new();
            check_verified_commit(&spec, &last, doc, &mut findings);
            match expected_fragment {
                None => assert!(findings.is_empty(), "{doc:?}: {findings:?}"),
                Some(fragment) => {
                    assert_eq!(findings.len(), 1, "{doc:?}: {findings:?}");
                    assert!(
                        findings[0].message.contains(fragment),
                        "{doc:?}: {}",
                        findings[0].message
                    );
                }
            }
        }
    }

    #[test]
    fn merge_commits_enforce_role_paths_only_on_manual_merge_changes() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let run_git = |args: &[&str]| {
            let mut all = vec![
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@localhost",
                "-c",
                "commit.gpgsign=false",
            ];
            all.extend_from_slice(args);
            git::run(root, &all).unwrap().trim().to_owned()
        };
        std::fs::create_dir_all(root.join("specs/002-sign-in")).unwrap();
        std::fs::write(
            root.join("specs/002-sign-in/spec.md"),
            "# 002\n\n## Risk tier\n\nTier 1.\n",
        )
        .unwrap();
        std::fs::create_dir_all(root.join("quality")).unwrap();
        std::fs::write(root.join("quality/roles.yaml"), ROLES_YAML).unwrap();
        std::fs::write(root.join("README.md"), "base\n").unwrap();
        run_git(&["init", "--quiet", "--initial-branch=main"]);
        run_git(&["add", "--all"]);
        run_git(&["commit", "--quiet", "-m", "chore: base"]);

        run_git(&["checkout", "--quiet", "-b", "impl/002-sign-in"]);
        std::fs::create_dir_all(root.join("services/auth")).unwrap();
        std::fs::write(root.join("services/auth/lib.rs"), "pub fn ok() {}\n").unwrap();
        run_git(&["add", "--all"]);
        run_git(&[
            "commit",
            "--quiet",
            "-m",
            "feat: auth\n\nSpec: 002\nRole: implementer\nSession: s1\nAgent: test\nModel: m1",
        ]);

        run_git(&["checkout", "--quiet", "main"]);
        std::fs::write(root.join("AGENTS.md"), "upstream rule\n").unwrap();
        run_git(&["add", "--all"]);
        run_git(&["commit", "--quiet", "-m", "docs: upstream AGENTS"]);

        run_git(&["checkout", "--quiet", "impl/002-sign-in"]);
        run_git(&[
            "merge",
            "--quiet",
            "--no-ff",
            "main",
            "-m",
            "chore: clean merge\n\nSpec: 002\nRole: implementer\nSession: s1\nAgent: test\nModel: m1",
        ]);
        let repo = Repo::new(root.to_path_buf(), None);
        let base = git::merge_base(root, Some("main")).unwrap();
        let commits = git::commits(root, &format!("{base}..HEAD")).unwrap();
        let committed_specs = git::specs_at(root, "HEAD").unwrap();
        let mut clean_findings = Vec::new();
        spec_commits(
            &repo,
            &roles(),
            &committed_specs,
            &commits,
            &mut clean_findings,
        )
        .unwrap();
        assert!(clean_findings.is_empty(), "{clean_findings:?}");

        run_git(&["checkout", "--quiet", "main"]);
        std::fs::write(root.join("README.md"), "main edit\n").unwrap();
        run_git(&["commit", "--quiet", "-am", "docs: main readme"]);

        run_git(&["checkout", "--quiet", "impl/002-sign-in"]);
        run_git(&["merge", "--quiet", "--no-ff", "--no-commit", "main"]);
        std::fs::write(root.join("AGENTS.md"), "tampered during merge\n").unwrap();
        run_git(&["add", "--all"]);
        run_git(&[
            "commit",
            "--quiet",
            "-m",
            "chore: evil merge\n\nSpec: 002\nRole: implementer\nSession: s1\nAgent: test\nModel: m1",
        ]);
        let base = git::merge_base(root, Some("main")).unwrap();
        let commits = git::commits(root, &format!("{base}..HEAD")).unwrap();
        let committed_specs = git::specs_at(root, "HEAD").unwrap();
        let mut evil_findings = Vec::new();
        spec_commits(
            &repo,
            &roles(),
            &committed_specs,
            &commits,
            &mut evil_findings,
        )
        .unwrap();
        assert_eq!(evil_findings.len(), 1, "{evil_findings:?}");
        assert!(evil_findings[0].message.contains("AGENTS.md"));
        assert!(evil_findings[0].message.contains("implementer"));
    }

    #[test]
    fn test_author_export_pins_product_without_exposing_source_checkout() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("source");
        std::fs::create_dir_all(root.join("specs/002-sign-in")).unwrap();
        std::fs::create_dir_all(root.join("services/auth")).unwrap();
        std::fs::create_dir_all(root.join("quality")).unwrap();
        std::fs::write(root.join("MODULE.bazel"), "module(name = \"src\")\n").unwrap();
        std::fs::write(
            root.join("quality/roles.yaml"),
            "version: 1\nprotected_paths: []\nroles:\n  test-author:\n    reads: [specs/**, quality/**]\n    writes: ['specs/{spec}/acceptance.lock']\n  implementer:\n    reads: ['**']\n    writes: ['**']\ncommit_trailers:\n  required: [Spec, Role]\n  maintenance_required: [Role]\n",
        )
        .unwrap();
        std::fs::write(root.join("specs/002-sign-in/spec.md"), "# Spec\n").unwrap();
        std::fs::write(root.join("services/auth/lib.rs"), "pub fn secret() {}\n").unwrap();
        let run_git = |cwd: &Path, args: &[&str]| {
            let mut all = vec![
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@localhost",
                "-c",
                "commit.gpgsign=false",
            ];
            all.extend_from_slice(args);
            git::run(cwd, &all).unwrap().trim().to_owned()
        };
        run_git(&root, &["init", "--quiet", "--initial-branch=main"]);
        run_git(&root, &["add", "--all"]);
        run_git(&root, &["commit", "--quiet", "-m", "chore: base"]);
        let base_sha = run_git(&root, &["rev-parse", "HEAD"]);

        let bin = dir.path().join("pinned-bin");
        std::fs::write(&bin, "#!/bin/sh\necho pinned\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let repo = Repo::new(root.clone(), None);
        let spec = SpecDir::parse("002-sign-in").unwrap();

        assert!(start(&repo, "implementer", &spec, Some("main"), None, Some(&bin)).is_err());

        let export_dir = dir.path().join("export");
        let started = start(
            &repo,
            "test-author",
            &spec,
            Some("main"),
            Some(export_dir.clone()),
            Some(&bin),
        )
        .unwrap();
        assert!(!export_dir.join("services").exists());
        assert!(!export_dir.join("MODULE.bazel").exists());
        assert!(run_git(&export_dir, &["remote"]).is_empty());
        let meta_text = std::fs::read_to_string(export_dir.join(repo::ISOLATED_METADATA)).unwrap();
        assert!(!meta_text.contains(&root.display().to_string()));
        assert!(!meta_text.contains(&bin.display().to_string()));
        let exported = Repo::find(&export_dir, None).unwrap();
        assert!(exported.is_isolated());
        let meta = IsolatedMetadata::load(&exported).unwrap();
        assert_eq!(meta.base, base_sha);
        assert_eq!(meta.spec, "002-sign-in");
        let copied = meta.verify_product(&exported).unwrap();
        assert_eq!(
            copied.file_name().and_then(|name| name.to_str()),
            Some("aperture")
        );
        assert!(
            std::fs::symlink_metadata(&copied)
                .unwrap()
                .file_type()
                .is_file()
        );
        assert!(started.notes.iter().any(|note| note.contains(&base_sha)));
    }

    #[test]
    fn a_test_pull_request_without_acceptance_lock_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let run_git = |args: &[&str]| {
            let mut all = vec![
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@localhost",
                "-c",
                "commit.gpgsign=false",
            ];
            all.extend_from_slice(args);
            git::run(root, &all).unwrap().trim().to_owned()
        };
        std::fs::create_dir_all(root.join("specs/002-sign-in")).unwrap();
        std::fs::write(
            root.join("specs/002-sign-in/spec.md"),
            "# 002\n\n## Risk tier\n\nTier 1.\n",
        )
        .unwrap();
        std::fs::create_dir_all(root.join("quality")).unwrap();
        std::fs::write(root.join("quality/roles.yaml"), ROLES_YAML).unwrap();
        std::fs::write(
            root.join("quality/review-rules.yaml"),
            "spec_layout:\n  spec_headings: []\n  plan_headings: []\nscenario_tags: []\nobservable: []\nbanned_phrases: []\nrisk_rules: []\nanti_cheat:\n  code_extensions: [rs, ts]\n  test_paths: []\n  rules: []\n",
        )
        .unwrap();
        run_git(&["init", "--quiet", "--initial-branch=main"]);
        run_git(&["add", "--all"]);
        run_git(&["commit", "--quiet", "-m", "chore: base"]);

        run_git(&["checkout", "--quiet", "-b", "test/002-sign-in"]);
        std::fs::create_dir_all(root.join("tests/acceptance/002-sign-in")).unwrap();
        std::fs::write(
            root.join("tests/acceptance/002-sign-in/ac-1.spec.ts"),
            "test('@AC-1 x', async () => {});\n",
        )
        .unwrap();
        run_git(&["add", "--all"]);
        run_git(&[
            "commit",
            "--quiet",
            "-m",
            "test: add sign-in test\n\nSpec: 002\nRole: test-author\nSession: s1\nAgent: test\nModel: m1",
        ]);
        let repo = Repo::new(root.to_path_buf(), None);
        let report = check(&repo, Some("main")).unwrap();
        assert_eq!(report.kind, Some(Kind::Test));
        assert_eq!(report.findings.len(), 1, "{:?}", report.findings);
        assert!(report.findings[0].message.contains("acceptance.lock"));

        std::fs::write(root.join("specs/002-sign-in/acceptance.lock"), "{}\n").unwrap();
        run_git(&["add", "--all"]);
        run_git(&[
            "commit",
            "--quiet",
            "-m",
            "test: lock sign-in tests\n\nSpec: 002\nRole: test-author\nSession: s1\nAgent: test\nModel: m1",
        ]);
        let locked_report = check(&repo, Some("main")).unwrap();
        assert!(
            locked_report.findings.is_empty(),
            "{:?}",
            locked_report.findings
        );
    }

    #[test]
    fn verified_commit_ignores_html_commented_out_records() {
        const CURRENT: &str = "0123456789ab";
        for doc in [
            "<!-- Last implementer commit verified: `1111111` -->\nLast implementer commit verified: `0123456789ab`.",
            "<!--\nLast implementer commit verified: `1111111`\n-->\nLast implementer commit verified: `0123456789ab`.",
            "<!-- Last implementer commit verified: `1111111` --> Last implementer commit verified: `0123456789ab`.",
            "Last implementer commit verified: `0123456789ab`. <!-- previous `1111111` -->",
        ] {
            assert_eq!(
                verified_commit(doc),
                VerifiedCommit::Named(CURRENT.into()),
                "doc: {doc}"
            );
        }
        assert_eq!(
            verified_commit("<!-- Last implementer commit verified: `1111111` -->"),
            VerifiedCommit::Missing
        );
    }

    #[test]
    fn role_check_reads_committed_head_evidence_and_ignores_worktree_edits() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let run_git = |args: &[&str]| {
            let mut all = vec![
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@localhost",
                "-c",
                "commit.gpgsign=false",
            ];
            all.extend_from_slice(args);
            git::run(root, &all).unwrap().trim().to_owned()
        };
        std::fs::create_dir_all(root.join("specs/002-sign-in")).unwrap();
        std::fs::create_dir_all(root.join("quality")).unwrap();
        std::fs::write(
            root.join("specs/002-sign-in/spec.md"),
            "# 002\n\n## Risk tier\n\nTier 2.\n",
        )
        .unwrap();
        std::fs::write(
            root.join("quality/roles.yaml"),
            format!("{ROLES_YAML}model_families:\n  fam:\n    - 'm-*'\n"),
        )
        .unwrap();
        std::fs::write(
            root.join("quality/review-rules.yaml"),
            "spec_layout:\n  spec_headings: []\n  plan_headings: []\nscenario_tags: []\nobservable: []\nbanned_phrases: []\nrisk_rules: []\nanti_cheat:\n  code_extensions: [rs, ts]\n  test_paths: []\n  rules: []\n",
        )
        .unwrap();
        run_git(&["init", "--quiet", "--initial-branch=main"]);
        run_git(&["add", "--all"]);
        run_git(&["commit", "--quiet", "-m", "chore: base"]);

        run_git(&["checkout", "--quiet", "-b", "impl/002-sign-in"]);
        std::fs::create_dir_all(root.join("services/auth")).unwrap();
        std::fs::write(root.join("services/auth/lib.rs"), "pub fn a() {}\n").unwrap();
        run_git(&["add", "--all"]);
        run_git(&[
            "commit",
            "--quiet",
            "-m",
            "feat: first\n\nSpec: 002\nRole: implementer\nSession: s1\nAgent: test\nModel: m-1",
        ]);
        let first_sha = run_git(&["rev-parse", "HEAD"]);
        std::fs::write(
            root.join("specs/002-sign-in/verification.md"),
            format!(
                "Last implementer commit verified: `{}`.\n",
                &first_sha[..12]
            ),
        )
        .unwrap();
        run_git(&["add", "--all"]);
        run_git(&[
            "commit",
            "--quiet",
            "-m",
            "docs: verify\n\nSpec: 002\nRole: verifier\nSession: s2\nAgent: test\nModel: m-2",
        ]);
        std::fs::write(root.join("services/auth/lib.rs"), "pub fn b() {}\n").unwrap();
        run_git(&["add", "--all"]);
        run_git(&[
            "commit",
            "--quiet",
            "-m",
            "fix: second\n\nSpec: 002\nRole: implementer\nSession: s1\nAgent: test\nModel: m-1",
        ]);
        let second_sha = run_git(&["rev-parse", "HEAD"]);

        std::fs::write(
            root.join("specs/002-sign-in/verification.md"),
            format!(
                "Last implementer commit verified: `{}`.\n",
                &second_sha[..12]
            ),
        )
        .unwrap();
        std::fs::write(
            root.join("specs/002-sign-in/spec.md"),
            "# 002\n\n## Risk tier\n\nTier 1.\n",
        )
        .unwrap();

        let repo = Repo::new(root.to_path_buf(), None);
        let report = check(&repo, Some("main")).unwrap();
        assert!(
            report
                .findings
                .iter()
                .any(|f| f.message.contains("is unverified")),
            "{:?}",
            report.findings
        );
        assert!(
            report
                .findings
                .iter()
                .any(|f| f.message.contains("model family")),
            "{:?}",
            report.findings
        );
    }

    #[test]
    fn test_author_export_preserves_non_ascii_and_literal_paths_and_requires_spec_in_base() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("source");
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::create_dir_all(root.join("quality")).unwrap();
        std::fs::write(root.join("MODULE.bazel"), "module(name = \"src\")\n").unwrap();
        std::fs::write(
            root.join("quality/roles.yaml"),
            "version: 1\nprotected_paths: []\nroles:\n  test-author:\n    reads: [specs/**, docs/**, quality/**]\n    writes: ['specs/{spec}/acceptance.lock']\ncommit_trailers:\n  required: [Spec, Role]\n  maintenance_required: [Role]\n",
        )
        .unwrap();
        std::fs::write(root.join("docs/plain.md"), "# plain\n").unwrap();
        let run_git = |cwd: &Path, args: &[&str]| {
            let mut all = vec![
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@localhost",
                "-c",
                "commit.gpgsign=false",
            ];
            all.extend_from_slice(args);
            git::run(cwd, &all).unwrap().trim().to_owned()
        };
        run_git(&root, &["init", "--quiet", "--initial-branch=main"]);
        run_git(&root, &["add", "--all"]);
        run_git(&root, &["commit", "--quiet", "-m", "chore: without spec"]);
        let old_base = run_git(&root, &["rev-parse", "HEAD"]);

        std::fs::create_dir_all(root.join("specs/002-sign-in")).unwrap();
        std::fs::write(root.join("specs/002-sign-in/spec.md"), "# 002\n").unwrap();
        std::fs::write(root.join("specs/002-sign-in/café.md"), "café\n").unwrap();
        std::fs::write(root.join("docs/note[1].md"), "literal\n").unwrap();
        run_git(&root, &["add", "--all"]);
        run_git(&root, &["commit", "--quiet", "-m", "feat: add spec"]);

        let repo = Repo::new(root.clone(), None);
        let spec = SpecDir::parse("002-sign-in").unwrap();

        let missing_dir = dir.path().join("missing-spec-export");
        let err = start(
            &repo,
            "test-author",
            &spec,
            Some(&old_base),
            Some(missing_dir.clone()),
            None,
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("002-sign-in"), "{err}");
        assert!(!missing_dir.exists());

        let export_dir = dir.path().join("ok-export");
        start(
            &repo,
            "test-author",
            &spec,
            Some("HEAD"),
            Some(export_dir.clone()),
            None,
        )
        .unwrap();
        assert!(export_dir.join("specs/002-sign-in/café.md").is_file());
        assert!(export_dir.join("docs/note[1].md").is_file());
        assert!(export_dir.join("docs/plain.md").is_file());
    }

    #[test]
    fn export_archives_are_isolated_and_cleaned_up() {
        let first = ExportArchive::new().unwrap();
        let second = ExportArchive::new().unwrap();
        assert_ne!(first.path(), second.path());
        assert_ne!(first.path().parent(), second.path().parent());

        std::fs::write(first.path(), b"first").unwrap();
        std::fs::write(second.path(), b"second").unwrap();
        let first_dir = first.path().parent().unwrap().to_path_buf();
        let second_path = second.path().to_path_buf();

        drop(first);
        assert!(!first_dir.exists());
        assert_eq!(std::fs::read(&second_path).unwrap(), b"second");

        let second_dir = second_path.parent().unwrap().to_path_buf();
        drop(second);
        assert!(!second_dir.exists());
    }

    #[test]
    fn dir_cleanup_refuses_existing_destination_without_removing_it_and_cleans_owned_directory() {
        let dir = tempfile::tempdir().unwrap();
        let existing = dir.path().join("existing");
        std::fs::create_dir(&existing).unwrap();
        std::fs::write(existing.join("keep.txt"), "intact").unwrap();

        let err = match DirCleanup::create(&existing) {
            Ok(_) => panic!("expected AlreadyExists error"),
            Err(err) => err.to_string(),
        };
        assert!(err.contains("already exists"), "{err}");
        assert_eq!(
            std::fs::read_to_string(existing.join("keep.txt")).unwrap(),
            "intact"
        );

        let owned = dir.path().join("nested/owned");
        let cleanup = DirCleanup::create(&owned).unwrap();
        assert!(owned.is_dir());
        std::fs::write(owned.join("partial.txt"), "tmp").unwrap();
        drop(cleanup);
        assert!(!owned.exists());

        let kept = dir.path().join("kept");
        let mut cleanup = DirCleanup::create(&kept).unwrap();
        std::fs::write(kept.join("done.txt"), "ok").unwrap();
        cleanup.disarm();
        drop(cleanup);
        assert_eq!(
            std::fs::read_to_string(kept.join("done.txt")).unwrap(),
            "ok"
        );
    }

    #[test]
    fn bootstrap_test_exemption_is_scoped_to_own_spec_and_shared_roots() {
        let delivery = bootstrap_paths("implementer", "001-delivery-tooling").unwrap();
        assert!(delivery.matches("tests/acceptance/001-delivery-tooling/ac-1.spec.ts"));
        assert!(delivery.matches("tests/acceptance/_harness/suite.ts"));
        assert!(delivery.matches("tests/acceptance/BUILD.bazel"));
        assert!(delivery.matches("tests/acceptance/package.json"));
        assert!(delivery.matches("tests/acceptance/pnpm-lock.yaml"));
        assert!(delivery.matches("tests/acceptance/playwright.config.ts"));
        assert!(delivery.matches("tests/acceptance/tsconfig.json"));
        assert!(!delivery.matches("tests/acceptance/002-sign-in/ac-1.spec.ts"));
        assert!(!delivery.matches("tests/acceptance/000-boot/ac-1.spec.ts"));

        let boot = bootstrap_paths("implementer", "000-boot").unwrap();
        assert!(boot.matches("tests/acceptance/000-boot/ac-1.spec.ts"));
        assert!(boot.matches("tests/acceptance/_harness/steps.ts"));
        assert!(!boot.matches("tests/acceptance/001-delivery-tooling/ac-1.spec.ts"));
        assert!(!boot.matches("tests/acceptance/002-sign-in/ac-1.spec.ts"));
    }

    #[test]
    fn role_check_uses_merge_base_policy_by_default_and_honors_explicit_tooling() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        let run_git = |args: &[&str]| {
            let mut all = vec![
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@localhost",
                "-c",
                "commit.gpgsign=false",
            ];
            all.extend_from_slice(args);
            git::run(&root, &all).unwrap().trim().to_owned()
        };
        std::fs::create_dir_all(root.join("specs/002-sign-in")).unwrap();
        std::fs::create_dir_all(root.join("quality")).unwrap();
        std::fs::write(
            root.join("specs/002-sign-in/spec.md"),
            "# 002\n\n## Risk tier\n\nTier 1.\n",
        )
        .unwrap();
        std::fs::write(root.join("quality/roles.yaml"), ROLES_YAML).unwrap();
        std::fs::write(
            root.join("quality/review-rules.yaml"),
            "spec_layout:\n  spec_headings: []\n  plan_headings: []\nscenario_tags: []\nobservable: []\nbanned_phrases: []\nrisk_rules: []\nanti_cheat:\n  code_extensions: [rs, ts]\n  test_paths: []\n  rules: []\n",
        )
        .unwrap();
        std::fs::write(root.join("AGENTS.md"), "base\n").unwrap();
        run_git(&["init", "--quiet", "--initial-branch=main"]);
        run_git(&["add", "--all"]);
        run_git(&["commit", "--quiet", "-m", "chore: base"]);

        run_git(&["checkout", "--quiet", "-b", "impl/002-sign-in"]);
        std::fs::write(root.join("AGENTS.md"), "edited\n").unwrap();
        run_git(&["add", "--all"]);
        run_git(&[
            "commit",
            "--quiet",
            "-m",
            "feat: touch protected\n\nSpec: 002\nRole: implementer\nSession: s1\nAgent: test\nModel: m1",
        ]);
        let impl_sha = run_git(&["rev-parse", "HEAD"]);
        std::fs::write(
            root.join("specs/002-sign-in/verification.md"),
            format!("Last implementer commit verified: `{}`.\n", &impl_sha[..12]),
        )
        .unwrap();
        run_git(&["add", "--all"]);
        run_git(&[
            "commit",
            "--quiet",
            "-m",
            "docs: verify\n\nSpec: 002\nRole: verifier\nSession: s2\nAgent: test\nModel: m2",
        ]);

        let relaxed_roles = ROLES_YAML.replace("AGENTS.md, ", "");
        std::fs::write(root.join("quality/roles.yaml"), &relaxed_roles).unwrap();

        let default_repo = Repo::new(root.clone(), None);
        let default_report = check(&default_repo, Some("main")).unwrap();
        assert!(
            default_report
                .findings
                .iter()
                .any(|f| f.message.contains("AGENTS.md")),
            "{:?}",
            default_report.findings
        );

        let trusted = dir.path().join("trusted");
        std::fs::create_dir_all(trusted.join("quality")).unwrap();
        std::fs::write(trusted.join("quality/roles.yaml"), &relaxed_roles).unwrap();
        std::fs::write(
            trusted.join("quality/review-rules.yaml"),
            "spec_layout:\n  spec_headings: []\n  plan_headings: []\nscenario_tags: []\nobservable: []\nbanned_phrases: []\nrisk_rules: []\nanti_cheat:\n  code_extensions: [rs, ts]\n  test_paths: []\n  rules: []\n",
        )
        .unwrap();
        let explicit_repo = Repo::new(root, Some(trusted));
        let explicit_report = check(&explicit_repo, Some("main")).unwrap();
        assert!(
            explicit_report.findings.is_empty(),
            "{:?}",
            explicit_report.findings
        );
    }

    #[test]
    fn export_commit_args_disables_gpg_signing_only_for_synthetic_commit() {
        let args = export_commit_args("chore: export");
        assert!(
            args.windows(2)
                .any(|pair| pair == ["-c", "commit.gpgsign=false"])
        );
        let commit_pos = args.iter().position(|arg| *arg == "commit").unwrap();
        let sign_pos = args
            .iter()
            .position(|arg| *arg == "commit.gpgsign=false")
            .unwrap();
        assert!(sign_pos < commit_pos);
    }

    #[test]
    fn test_author_export_fails_and_cleans_up_when_spec_is_excluded_from_archive() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("source");
        std::fs::create_dir_all(root.join("specs/002-sign-in")).unwrap();
        std::fs::create_dir_all(root.join("quality")).unwrap();
        std::fs::write(
            root.join("quality/roles.yaml"),
            "version: 1\nprotected_paths: []\nroles:\n  test-author:\n    reads: [specs/**, quality/**]\n    writes: ['specs/{spec}/acceptance.lock']\ncommit_trailers:\n  required: [Spec, Role]\n  maintenance_required: [Role]\n",
        )
        .unwrap();
        std::fs::write(root.join("specs/002-sign-in/spec.md"), "# 002\n").unwrap();
        std::fs::write(
            root.join(".gitattributes"),
            "specs/002-sign-in/spec.md export-ignore\n",
        )
        .unwrap();
        let run_git = |args: &[&str]| {
            let mut all = vec![
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@localhost",
                "-c",
                "commit.gpgsign=false",
            ];
            all.extend_from_slice(args);
            git::run(&root, &all).unwrap().trim().to_owned()
        };
        run_git(&["init", "--quiet", "--initial-branch=main"]);
        run_git(&["add", "--all"]);
        run_git(&["commit", "--quiet", "-m", "chore: base"]);

        let repo = Repo::new(root, None);
        let spec = SpecDir::parse("002-sign-in").unwrap();
        let export_dir = dir.path().join("export");
        let err = start(
            &repo,
            "test-author",
            &spec,
            Some("main"),
            Some(export_dir.clone()),
            None,
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("specs/002-sign-in/spec.md"), "{err}");
        assert!(!export_dir.exists());
    }
}
