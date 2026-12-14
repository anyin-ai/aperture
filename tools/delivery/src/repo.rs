use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::{git, lock};

pub const SPECS: &str = "specs";
pub const ACCEPTANCE: &str = "tests/acceptance";
pub const HARNESS: &str = "tests/acceptance/_harness";
pub const ISOLATED_METADATA: &str = ".git/aperture/test-author.json";
pub const ISOLATED_PRODUCT: &str = ".git/aperture/bin/aperture";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IsolatedProduct {
    pub path: String,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IsolatedMetadata {
    pub version: u32,
    pub role: String,
    pub spec: String,
    pub base: String,
    pub product: Option<IsolatedProduct>,
}

impl IsolatedMetadata {
    pub fn load(repo: &Repo) -> Result<Self> {
        let path = repo.path(ISOLATED_METADATA);
        let meta = std::fs::symlink_metadata(&path).map_err(|error| Error::io(&path, &error))?;
        if !meta.file_type().is_file() {
            return Err(Error::new(format!(
                "{ISOLATED_METADATA} must be a regular file, not a symlink or directory"
            )));
        }
        let text = crate::error::read(&path)?;
        let parsed: Self = serde_json::from_str(&text)
            .map_err(|error| Error::new(format!("{ISOLATED_METADATA}: {error}")))?;
        parsed.validate(repo)?;
        Ok(parsed)
    }

    pub fn write(&self, root: &Path) -> Result<()> {
        let mut text = serde_json::to_string_pretty(self)
            .map_err(|error| Error::new(format!("cannot write {ISOLATED_METADATA}: {error}")))?;
        text.push('\n');
        crate::error::write(&root.join(ISOLATED_METADATA), &text)
    }

    fn validate(&self, repo: &Repo) -> Result<()> {
        if self.version != 1 {
            return Err(Error::new(format!(
                "{ISOLATED_METADATA}: unsupported version {}",
                self.version
            )));
        }
        if self.role != "test-author" {
            return Err(Error::new(format!(
                "{ISOLATED_METADATA}: expected role \"test-author\", got {:?}",
                self.role
            )));
        }
        let Some(parsed) = SpecDir::parse(&self.spec) else {
            return Err(Error::new(format!(
                "{ISOLATED_METADATA}: invalid spec name {:?}",
                self.spec
            )));
        };
        let resolved = repo.resolve(&parsed.name).map_err(|_| {
            Error::new(format!(
                "{ISOLATED_METADATA}: bound spec {:?} does not exist in {SPECS}/",
                self.spec
            ))
        })?;
        if resolved.name != self.spec {
            return Err(Error::new(format!(
                "{ISOLATED_METADATA}: spec {:?} does not match {:?}",
                self.spec, resolved.name
            )));
        }
        if !is_lower_hex(&self.base, 40) {
            return Err(Error::new(format!(
                "{ISOLATED_METADATA}: base {:?} must be a 40-character lowercase commit SHA",
                self.base
            )));
        }
        if let Some(product) = &self.product {
            if product.path != ISOLATED_PRODUCT {
                return Err(Error::new(format!(
                    "{ISOLATED_METADATA}: product path {:?} must be {:?}",
                    product.path, ISOLATED_PRODUCT
                )));
            }
            if !is_lower_hex(&product.sha256, 64) {
                return Err(Error::new(format!(
                    "{ISOLATED_METADATA}: product sha256 {:?} must be a 64-character lowercase SHA-256",
                    product.sha256
                )));
            }
        }
        self.verify_preparation_commit(repo)?;
        Ok(())
    }

    fn verify_preparation_commit(&self, repo: &Repo) -> Result<()> {
        let roots: Vec<String> = git::run(&repo.root, &["rev-list", "--max-parents=0", "HEAD"])
            .map_err(|error| {
                Error::new(format!(
                    "{ISOLATED_METADATA}: cannot read the export preparation commit: {error}"
                ))
            })?
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_owned)
            .collect();
        let [root_sha] = roots.as_slice() else {
            return Err(Error::new(format!(
                "{ISOLATED_METADATA}: expected 1 export root commit, found {}",
                roots.len()
            )));
        };
        let commits = git::commits(&repo.root, root_sha)?;
        let Some(root_commit) = commits.first() else {
            return Err(Error::new(format!(
                "{ISOLATED_METADATA}: cannot inspect export root commit {root_sha}"
            )));
        };
        let check_trailer = |key: &str, expected: &str| -> Result<()> {
            match root_commit.trailer(key) {
                Some(actual) if actual == expected => Ok(()),
                Some(actual) => Err(Error::new(format!(
                    "{ISOLATED_METADATA}: {key} {expected:?} does not match the export root commit's recorded {key} {actual:?}"
                ))),
                None => Err(Error::new(format!(
                    "{ISOLATED_METADATA}: export root commit {} has no {key} preparation trailer",
                    root_commit.short()
                ))),
            }
        };
        check_trailer("Spec", &self.spec)?;
        check_trailer("Base", &self.base)?;
        let expected_product = self
            .product
            .as_ref()
            .map_or("none", |product| product.sha256.as_str());
        check_trailer("Product-Sha256", expected_product)?;
        Ok(())
    }

    pub fn verify_product(&self, repo: &Repo) -> Result<PathBuf> {
        let Some(product) = &self.product else {
            return Err(Error::new(format!(
                "no pinned product binary was supplied for this isolated test-author directory; re-run `aperture dev role start test-author {} --product <path>` from a full checkout",
                self.spec
            )));
        };
        let path = repo.path(&product.path);
        let meta = std::fs::symlink_metadata(&path).map_err(|_| {
            Error::new(format!(
                "the pinned product binary {} is missing; re-prepare this test-author directory with `--product <path>`",
                product.path
            ))
        })?;
        if !meta.file_type().is_file() {
            return Err(Error::new(format!(
                "the pinned product binary {} must be a regular file, not a symlink or directory",
                product.path
            )));
        }
        if !is_executable(&meta) {
            return Err(Error::new(format!(
                "the pinned product binary {} is not executable",
                product.path
            )));
        }
        let actual = lock::sha256(&path)?;
        if actual != product.sha256 {
            return Err(Error::new(format!(
                "the pinned product binary {} has sha256 {actual}, expected {}",
                product.path, product.sha256
            )));
        }
        Ok(path)
    }

    pub fn stage_product(&self, repo: &Repo) -> Result<StagedProduct> {
        let Some(product) = &self.product else {
            return Err(Error::new(format!(
                "no pinned product binary was supplied for this isolated test-author directory; re-run `aperture dev role start test-author {} --product <path>` from a full checkout",
                self.spec
            )));
        };
        let source = repo.path(&product.path);
        let meta = std::fs::symlink_metadata(&source).map_err(|_| {
            Error::new(format!(
                "the pinned product binary {} is missing; re-prepare this test-author directory with `--product <path>`",
                product.path
            ))
        })?;
        if !meta.file_type().is_file() {
            return Err(Error::new(format!(
                "the pinned product binary {} must be a regular file, not a symlink or directory",
                product.path
            )));
        }
        if !is_executable(&meta) {
            return Err(Error::new(format!(
                "the pinned product binary {} is not executable",
                product.path
            )));
        }
        let staged = StagedProduct::create(&source)?;
        let actual = lock::sha256(staged.binary())?;
        if actual != product.sha256 {
            return Err(Error::new(format!(
                "the pinned product binary {} has sha256 {actual}, expected {}",
                product.path, product.sha256
            )));
        }
        Ok(staged)
    }
}

#[derive(Debug)]
pub struct StagedProduct {
    dir: PathBuf,
    binary: PathBuf,
}

impl StagedProduct {
    fn create(source: &Path) -> Result<Self> {
        let base = std::env::temp_dir();
        let pid = std::process::id();
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        let mut dir = None;
        for attempt in 0u32..1000 {
            let candidate = base.join(format!("aperture-staged-{pid}-{nanos}-{attempt}"));
            match std::fs::create_dir(&candidate) {
                Ok(()) => {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        std::fs::set_permissions(
                            &candidate,
                            std::fs::Permissions::from_mode(0o700),
                        )
                        .map_err(|error| Error::io(&candidate, &error))?;
                    }
                    dir = Some(candidate);
                    break;
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(Error::io(&candidate, &error)),
            }
        }
        let Some(dir) = dir else {
            return Err(Error::new("cannot allocate private staging directory"));
        };
        let binary = dir.join("aperture");
        let staged = Self { dir, binary };
        std::fs::copy(source, &staged.binary).map_err(|error| Error::io(&staged.binary, &error))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&staged.binary, std::fs::Permissions::from_mode(0o500))
                .map_err(|error| Error::io(&staged.binary, &error))?;
        }
        Ok(staged)
    }

    pub fn binary(&self) -> &Path {
        &self.binary
    }
}

impl Drop for StagedProduct {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn is_lower_hex(value: &str, len: usize) -> bool {
    value.len() == len
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}

#[cfg(unix)]
pub fn is_executable(metadata: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    metadata.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
pub fn is_executable(_metadata: &std::fs::Metadata) -> bool {
    true
}

#[derive(Debug, Clone)]
pub struct Repo {
    pub root: PathBuf,
    pub tooling: PathBuf,
}

impl Repo {
    pub fn new(root: PathBuf, tooling: Option<PathBuf>) -> Self {
        let tooling = tooling.unwrap_or_else(|| root.clone());
        Self { root, tooling }
    }

    pub fn is_isolated(&self) -> bool {
        !self.root.join("MODULE.bazel").is_file() && self.root.join(ISOLATED_METADATA).is_file()
    }

    pub fn find(start: &Path, tooling: Option<PathBuf>) -> Result<Self> {
        start
            .ancestors()
            .find(|dir| {
                dir.join(crate::rules::ROLES).is_file()
                    && (dir.join("MODULE.bazel").is_file() || dir.join(ISOLATED_METADATA).is_file())
            })
            .map(|root| Self::new(root.to_path_buf(), tooling))
            .ok_or_else(|| {
                Error::new(format!(
                    "not inside an Aperture checkout: no {} in {} or above",
                    crate::rules::ROLES,
                    start.display()
                ))
            })
    }

    pub fn path(&self, relative: &str) -> PathBuf {
        self.root.join(relative)
    }

    pub fn specs(&self) -> Result<Vec<SpecDir>> {
        let dir = self.root.join(SPECS);
        let entries = std::fs::read_dir(&dir).map_err(|error| Error::io(&dir, &error))?;
        let mut specs: Vec<SpecDir> = entries
            .filter_map(|entry| {
                let entry = entry.ok()?;
                if !entry.file_type().ok()?.is_dir() {
                    return None;
                }
                SpecDir::parse(&entry.file_name().to_string_lossy())
            })
            .collect();
        specs.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(specs)
    }

    pub fn resolve(&self, reference: &str) -> Result<SpecDir> {
        let reference = reference.trim();
        let specs = self.specs()?;
        let found: Vec<&SpecDir> = specs
            .iter()
            .filter(|spec| spec.matches(reference))
            .collect();
        match found.as_slice() {
            [spec] => Ok((*spec).clone()),
            [] => Err(Error::new(format!(
                "no spec named {reference:?} in {SPECS}/"
            ))),
            _ => Err(Error::new(format!(
                "{reference:?} names more than one spec: {}",
                found
                    .iter()
                    .map(|spec| spec.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ))),
        }
    }

    pub fn state(&self, spec: &SpecDir) -> State {
        if self.root.join(spec.verification()).is_file() {
            State::Delivered
        } else if self.root.join(spec.lock()).is_file() {
            State::Tested
        } else {
            State::Approved
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SpecDir {
    pub number: String,
    pub slug: String,
    pub name: String,
}

impl SpecDir {
    pub fn parse(name: &str) -> Option<Self> {
        let (number, slug) = name.split_once('-')?;
        if number.len() != 3 || !number.bytes().all(|b| b.is_ascii_digit()) || slug.is_empty() {
            return None;
        }
        Some(Self {
            number: number.to_owned(),
            slug: slug.to_owned(),
            name: name.to_owned(),
        })
    }

    pub fn matches(&self, reference: &str) -> bool {
        reference == self.name || reference == self.slug || reference == self.number
    }

    pub fn dir(&self) -> String {
        format!("{SPECS}/{}", self.name)
    }

    pub fn file(&self, name: &str) -> String {
        format!("{SPECS}/{}/{name}", self.name)
    }

    pub fn spec(&self) -> String {
        self.file("spec.md")
    }

    pub fn plan(&self) -> String {
        self.file("plan.md")
    }

    pub fn lock(&self) -> String {
        self.file("acceptance.lock")
    }

    pub fn verification(&self) -> String {
        self.file("verification.md")
    }

    pub fn disputes(&self) -> String {
        self.file("disputes.md")
    }

    pub fn tests(&self) -> String {
        format!("{ACCEPTANCE}/{}", self.name)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Approved,
    Tested,
    Delivered,
}

impl fmt::Display for State {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Approved => "approved",
            Self::Tested => "tested",
            Self::Delivered => "delivered",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checkout(specs: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for spec in specs {
            std::fs::create_dir_all(dir.path().join(SPECS).join(spec)).unwrap();
        }
        dir
    }

    #[test]
    fn a_spec_is_found_by_number_slug_or_name() {
        let dir = checkout(&["001-good", "002-two-whens"]);
        let repo = Repo::new(dir.path().to_path_buf(), None);
        assert_eq!(repo.resolve("good").unwrap().name, "001-good");
        assert_eq!(repo.resolve("002").unwrap().name, "002-two-whens");
        assert_eq!(repo.resolve("001-good").unwrap().slug, "good");
        assert!(repo.resolve("missing").is_err());
    }

    #[test]
    fn folders_without_a_number_are_not_specs() {
        let dir = checkout(&["001-good", "notes", "12-short"]);
        let repo = Repo::new(dir.path().to_path_buf(), None);
        let names: Vec<_> = repo.specs().unwrap().into_iter().map(|s| s.name).collect();
        assert_eq!(names, ["001-good"]);
    }

    #[test]
    fn the_state_is_read_from_the_files() {
        let dir = checkout(&["001-good"]);
        let repo = Repo::new(dir.path().to_path_buf(), None);
        let spec = repo.resolve("good").unwrap();
        assert_eq!(repo.state(&spec), State::Approved);
        std::fs::write(dir.path().join(spec.lock()), "{}").unwrap();
        assert_eq!(repo.state(&spec), State::Tested);
        std::fs::write(dir.path().join(spec.verification()), "").unwrap();
        assert_eq!(repo.state(&spec), State::Delivered);
    }

    #[test]
    fn isolated_discovery_and_metadata_validation_fail_closed() {
        let dir = checkout(&["002-sign-in", "003-other"]);
        let root = dir.path();
        std::fs::create_dir_all(root.join("quality")).unwrap();
        std::fs::write(root.join("quality/roles.yaml"), "version: 1\n").unwrap();
        let valid_base = "a".repeat(40);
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
            git::run(root, &all).unwrap()
        };
        run_git(&["init", "--quiet", "--initial-branch=main"]);
        let bin = root.join(ISOLATED_PRODUCT);
        assert_eq!(bin.file_name().and_then(|n| n.to_str()), Some("aperture"));
        std::fs::create_dir_all(bin.parent().unwrap()).unwrap();
        std::fs::write(&bin, "#!/bin/sh\necho ok\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let sha = lock::sha256(&bin).unwrap();
        run_git(&["add", "--all"]);
        run_git(&[
            "commit",
            "--quiet",
            "-m",
            &format!(
                "chore: export\n\nSpec: 002-sign-in\nBase: {valid_base}\nProduct-Sha256: {sha}"
            ),
        ]);
        let meta = IsolatedMetadata {
            version: 1,
            role: "test-author".into(),
            spec: "002-sign-in".into(),
            base: valid_base.clone(),
            product: Some(IsolatedProduct {
                path: ISOLATED_PRODUCT.into(),
                sha256: sha.clone(),
            }),
        };
        meta.write(root).unwrap();

        let found = Repo::find(&root.join("specs/002-sign-in"), None).unwrap();
        assert!(found.is_isolated());
        let loaded = IsolatedMetadata::load(&found).unwrap();
        assert_eq!(loaded, meta);
        assert_eq!(loaded.verify_product(&found).unwrap(), bin);

        let staged = loaded.stage_product(&found).unwrap();
        let staged_path = staged.binary().to_path_buf();
        assert_eq!(
            staged_path.file_name().and_then(|n| n.to_str()),
            Some("aperture")
        );
        assert_ne!(staged_path, bin);
        std::fs::write(&bin, "#!/bin/sh\necho replaced\n").unwrap();
        assert_eq!(
            std::fs::read_to_string(&staged_path).unwrap(),
            "#!/bin/sh\necho ok\n"
        );
        drop(staged);
        assert!(!staged_path.exists());
        assert!(loaded.stage_product(&found).is_err());

        let mismatch = loaded.verify_product(&found).unwrap_err().to_string();
        assert!(mismatch.contains(&sha), "{mismatch}");

        std::fs::remove_file(&bin).unwrap();
        assert!(loaded.verify_product(&found).is_err());

        for bad in [
            IsolatedMetadata {
                version: 2,
                ..meta.clone()
            },
            IsolatedMetadata {
                role: "implementer".into(),
                ..meta.clone()
            },
            IsolatedMetadata {
                spec: "003-other".into(),
                ..meta.clone()
            },
            IsolatedMetadata {
                base: "1".repeat(40),
                ..meta.clone()
            },
            IsolatedMetadata {
                base: "short".into(),
                ..meta.clone()
            },
            IsolatedMetadata {
                product: None,
                ..meta.clone()
            },
            IsolatedMetadata {
                product: Some(IsolatedProduct {
                    path: "../outside".into(),
                    sha256: sha.clone(),
                }),
                ..meta.clone()
            },
            IsolatedMetadata {
                product: Some(IsolatedProduct {
                    path: ISOLATED_PRODUCT.into(),
                    sha256: "0".repeat(64),
                }),
                ..meta.clone()
            },
        ] {
            bad.write(root).unwrap();
            assert!(IsolatedMetadata::load(&found).is_err(), "{bad:?}");
        }

        meta.write(root).unwrap();
        std::fs::write(root.join("MODULE.bazel"), "module(name = \"full\")\n").unwrap();
        assert!(!Repo::find(root, None).unwrap().is_isolated());
    }
}
