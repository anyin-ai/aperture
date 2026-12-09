use std::fmt;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};

pub const SPECS: &str = "specs";
pub const ACCEPTANCE: &str = "tests/acceptance";
pub const HARNESS: &str = "tests/acceptance/_harness";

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

    pub fn find(start: &Path, tooling: Option<PathBuf>) -> Result<Self> {
        start
            .ancestors()
            .find(|dir| {
                dir.join("MODULE.bazel").is_file() && dir.join(crate::rules::ROLES).is_file()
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
}
