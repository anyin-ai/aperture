use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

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
        let target = repo.path(&spec.lock());
        let parent = target
            .parent()
            .ok_or_else(|| Error::new(format!("invalid lock path: {}", target.display())))?;
        std::fs::create_dir_all(parent).map_err(|error| Error::io(parent, &error))?;
        let pid = std::process::id();
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        let mut temp_path = None;
        let mut file = None;
        for attempt in 0u32..1000 {
            let candidate = parent.join(format!(".acceptance.lock.{pid}.{nanos}.{attempt}.tmp"));
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&candidate)
            {
                Ok(opened) => {
                    temp_path = Some(candidate);
                    file = Some(opened);
                    break;
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(Error::io(&candidate, &error)),
            }
        }
        let (Some(temp_path), Some(mut file)) = (temp_path, file) else {
            return Err(Error::new("cannot allocate temporary lock file"));
        };
        let write_result = (|| -> std::io::Result<()> {
            use std::io::Write as _;
            file.write_all(text.as_bytes())?;
            file.sync_all()?;
            Ok(())
        })();
        drop(file);
        if let Err(error) = write_result {
            let _ = std::fs::remove_file(&temp_path);
            return Err(Error::io(&temp_path, &error));
        }
        if let Err(error) = std::fs::rename(&temp_path, &target) {
            let _ = std::fs::remove_file(&temp_path);
            return Err(Error::io(&target, &error));
        }
        Ok(())
    }
}

pub fn sha256_bytes(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

pub fn sha256(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path).map_err(|error| Error::io(path, &error))?;
    Ok(sha256_bytes(&bytes))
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

pub fn playwright_package(acceptance: &Path) -> Result<PathBuf> {
    let direct = acceptance.join("node_modules/@playwright/test/package.json");
    if let Ok(resolved) = std::fs::canonicalize(&direct)
        && resolved.is_file()
    {
        return Ok(resolved);
    }
    let output = Command::new("node")
        .args([
            "-e",
            "console.log(require.resolve('@playwright/test/package.json', { paths: process.argv.slice(1) }))",
        ])
        .arg(acceptance)
        .output()
        .map_err(|error| Error::new(format!("cannot run node to locate Playwright: {error}")))?;
    if output.status.success() {
        let candidate = PathBuf::from(String::from_utf8_lossy(&output.stdout).trim());
        if candidate.is_file() {
            return Ok(std::fs::canonicalize(&candidate).unwrap_or(candidate));
        }
    }
    Err(Error::new(format!(
        "the test runner is not installed: run `pnpm install --frozen-lockfile --filter @aperture/acceptance` (or `pnpm install --dir {} --ignore-scripts --ignore-pnpmfile` in an isolated export)",
        repo::ACCEPTANCE
    )))
}

pub fn playwright_cli(acceptance: &Path) -> Result<PathBuf> {
    let package_json = playwright_package(acceptance)?;
    let package_dir = package_json.parent().ok_or_else(|| {
        Error::new(format!(
            "invalid @playwright/test package path: {}",
            package_json.display()
        ))
    })?;
    let text = crate::error::read(&package_json)?;
    let package: serde_json::Value = serde_json::from_str(&text)
        .map_err(|error| Error::new(format!("{}: {error}", package_json.display())))?;
    let bin = match &package["bin"] {
        serde_json::Value::String(path) => path.as_str(),
        serde_json::Value::Object(map) => map
            .get("playwright")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| {
                Error::new(format!(
                    "{} has no bin.playwright entry",
                    package_json.display()
                ))
            })?,
        _ => {
            return Err(Error::new(format!(
                "{} has no bin entry",
                package_json.display()
            )));
        }
    };
    let cli = package_dir.join(bin);
    std::fs::canonicalize(&cli).map_err(|error| {
        Error::new(format!(
            "cannot locate Playwright CLI at {}: {error}",
            cli.display()
        ))
    })
}

pub fn runner_version(repo: &Repo) -> Result<String> {
    let path = playwright_package(&repo.path(repo::ACCEPTANCE))?;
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

    #[test]
    fn playwright_cli_resolves_across_symlinked_wrapper_and_standalone_layouts() {
        let workspace = tempfile::tempdir().unwrap();
        let pkg = workspace
            .path()
            .join("node_modules/.pnpm/@playwright+test@1.65.2/node_modules/@playwright/test");
        std::fs::create_dir_all(&pkg).unwrap();
        std::fs::write(
            pkg.join("package.json"),
            r#"{"name":"@playwright/test","version":"1.65.2","bin":{"playwright":"cli.js"}}"#,
        )
        .unwrap();
        std::fs::write(pkg.join("cli.js"), "console.log('ok');\n").unwrap();

        let ws_nm = workspace.path().join("tests/acceptance/node_modules");
        std::fs::create_dir_all(ws_nm.join("@playwright")).unwrap();
        std::fs::create_dir_all(ws_nm.join(".bin")).unwrap();
        std::fs::write(
            ws_nm.join(".bin/playwright"),
            "#!/bin/sh\nexec node \"$basedir/../../../../node_modules/.pnpm/@playwright+test@1.65.2/node_modules/@playwright/test/cli.js\" \"$@\"\n",
        )
        .unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(
                "../../../../node_modules/.pnpm/@playwright+test@1.65.2/node_modules/@playwright/test",
                ws_nm.join("@playwright/test"),
            )
            .unwrap();
            let temp_checkout = tempfile::tempdir().unwrap();
            let acceptance = temp_checkout.path().join("tests/acceptance");
            std::fs::create_dir_all(&acceptance).unwrap();
            std::os::unix::fs::symlink(&ws_nm, acceptance.join("node_modules")).unwrap();
            let resolved = playwright_cli(&acceptance).unwrap();
            assert_eq!(resolved, std::fs::canonicalize(pkg.join("cli.js")).unwrap());
        }

        let standalone = tempfile::tempdir().unwrap();
        let standalone_pkg = standalone
            .path()
            .join("tests/acceptance/node_modules/@playwright/test");
        std::fs::create_dir_all(&standalone_pkg).unwrap();
        std::fs::write(
            standalone_pkg.join("package.json"),
            r#"{"name":"@playwright/test","version":"1.65.2","bin":"cli.js"}"#,
        )
        .unwrap();
        std::fs::write(standalone_pkg.join("cli.js"), "console.log('ok');\n").unwrap();
        let resolved = playwright_cli(&standalone.path().join("tests/acceptance")).unwrap();
        assert_eq!(
            resolved,
            std::fs::canonicalize(standalone_pkg.join("cli.js")).unwrap()
        );

        let empty = tempfile::tempdir().unwrap();
        assert!(playwright_cli(empty.path()).is_err());
    }
}
