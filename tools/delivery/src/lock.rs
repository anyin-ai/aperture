use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{Error, Result};
use crate::repo::{self, Repo, SpecDir};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lock {
    pub version: u32,
    pub spec: String,
    pub base: String,
    pub runner: String,
    pub harness: BTreeMap<String, String>,
    pub tests: Vec<LockedTest>,
    #[serde(default)]
    pub retires: Vec<Retired>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub support: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockedTest {
    pub file: String,
    pub scenario: String,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Retired {
    pub scenario: String,
    pub file: String,
    pub sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replacement: Option<String>,
}

impl Lock {
    pub fn load(repo: &Repo, spec: &SpecDir) -> Result<Option<Self>> {
        let path = repo.path(&spec.lock());
        if !path.is_file() {
            return Ok(None);
        }
        let text = crate::error::read(&path)?;
        serde_json::from_str(&text)
            .map(Some)
            .map_err(|error| Error::new(format!("{}: {error}", spec.lock())))
    }

    pub fn write(&self, repo: &Repo, spec: &SpecDir) -> Result<()> {
        let mut text = serde_json::to_string_pretty(self)
            .map_err(|error| Error::new(format!("cannot write the lock: {error}")))?;
        text.push('\n');
        crate::error::write(&repo.path(&spec.lock()), &text)
    }
}

pub fn sha256(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path).map_err(|error| Error::io(path, &error))?;
    Ok(hex(&Sha256::digest(&bytes)))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut out, byte| {
            let _ = write!(out, "{byte:02x}");
            out
        })
}

pub fn harness(repo: &Repo) -> Result<BTreeMap<String, String>> {
    let mut files = BTreeMap::new();
    let dir = repo.path(repo::HARNESS);
    if dir.is_dir() {
        collect(repo, &dir, &mut files)?;
    }
    Ok(files)
}

pub fn support(repo: &Repo, spec: &SpecDir) -> Result<BTreeMap<String, String>> {
    let mut files = BTreeMap::new();
    let dir = repo.path(&spec.tests());
    if dir.is_dir() {
        collect(repo, &dir, &mut files)?;
    }
    let tests = crate::acceptance::files(repo, spec)?;
    files.retain(|file, _| !tests.contains(file));
    Ok(files)
}

fn collect(repo: &Repo, dir: &Path, files: &mut BTreeMap<String, String>) -> Result<()> {
    let entries = std::fs::read_dir(dir).map_err(|error| Error::io(dir, &error))?;
    for entry in entries {
        let path = entry.map_err(|error| Error::io(dir, &error))?.path();
        if path.file_name().is_some_and(|name| name == "node_modules") {
            continue;
        }
        if path.is_dir() {
            collect(repo, &path, files)?;
        } else {
            files.insert(
                crate::acceptance::relative(&repo.root, &path),
                sha256(&path)?,
            );
        }
    }
    Ok(())
}

pub fn runner_version(repo: &Repo) -> Result<String> {
    let path = repo.path("tests/acceptance/node_modules/@playwright/test/package.json");
    let text = crate::error::read(&path)?;
    let package: serde_json::Value = serde_json::from_str(&text)
        .map_err(|error| Error::new(format!("{}: {error}", path.display())))?;
    let version = package["version"]
        .as_str()
        .ok_or_else(|| Error::new(format!("{} has no version", path.display())))?;
    Ok(format!("@playwright/test {version}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_is_lowercase_hex_of_the_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.txt");
        std::fs::write(&file, "abc").unwrap();
        assert_eq!(
            sha256(&file).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn the_harness_hash_has_one_entry_per_file() {
        let dir = tempfile::tempdir().unwrap();
        let harness_dir = dir.path().join(repo::HARNESS);
        std::fs::create_dir_all(harness_dir.join("inner")).unwrap();
        std::fs::write(harness_dir.join("steps.ts"), "a").unwrap();
        std::fs::write(harness_dir.join("inner/cli.ts"), "b").unwrap();
        let repo = Repo::new(dir.path().to_path_buf(), None);
        let hashes = harness(&repo).unwrap();
        assert_eq!(
            hashes.keys().collect::<Vec<_>>(),
            [
                "tests/acceptance/_harness/inner/cli.ts",
                "tests/acceptance/_harness/steps.ts"
            ]
        );
    }

    #[test]
    fn support_files_are_everything_beside_the_tests() {
        let dir = tempfile::tempdir().unwrap();
        let tests = dir.path().join("tests/acceptance/001-good");
        std::fs::create_dir_all(tests.join("fixtures/x")).unwrap();
        std::fs::write(tests.join("ac-1.spec.ts"), "a").unwrap();
        std::fs::write(tests.join("helper.ts"), "b").unwrap();
        std::fs::write(tests.join("fixtures/x/ac-1.spec.ts"), "c").unwrap();
        let repo = Repo::new(dir.path().to_path_buf(), None);
        let spec = SpecDir::parse("001-good").unwrap();
        assert_eq!(
            support(&repo, &spec).unwrap().keys().collect::<Vec<_>>(),
            [
                "tests/acceptance/001-good/fixtures/x/ac-1.spec.ts",
                "tests/acceptance/001-good/helper.ts"
            ]
        );
    }

    #[test]
    fn a_lock_round_trips_through_json() {
        let lock = Lock {
            version: 1,
            spec: "001-good".into(),
            base: "abc".into(),
            runner: "@playwright/test 1.65.2".into(),
            harness: BTreeMap::from([("h.ts".into(), "00".into())]),
            tests: vec![LockedTest {
                file: "t.spec.ts".into(),
                scenario: "@AC-1".into(),
                sha256: "11".into(),
            }],
            retires: vec![],
            support: BTreeMap::from([("helper.ts".into(), "22".into())]),
        };
        let text = serde_json::to_string(&lock).unwrap();
        assert_eq!(serde_json::from_str::<Lock>(&text).unwrap(), lock);
    }
}
