use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;
use std::time::{SystemTime, UNIX_EPOCH};

use regex::Regex;

use crate::repo::{self, Repo};

static PNPM_SPEC: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^pnpm@\d+\.\d+\.\d+(?:[+-][0-9A-Za-z.+-]+)?$").unwrap());
static GIT_VERSION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(\d+)\.(\d+)(?:\.\d+)?").unwrap());
static NODE_VERSION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^v?(\d+)\.(\d+)\.(\d+)(-[0-9A-Za-z.-]+)?(?:\+.*)?$").unwrap());
const MIN_GIT: (u32, u32) = (2, 36);

fn check_node_version(
    version: std::result::Result<String, String>,
) -> std::result::Result<String, String> {
    let raw = version?;
    let trimmed = raw.lines().next().unwrap_or_default().trim();
    let Some(captures) = NODE_VERSION.captures(trimmed) else {
        return Err(format!(
            "cannot parse Node.js version from {raw:?}; Node.js ^20.19.0, ^22.13.0, or >=24 is required"
        ));
    };
    let major: u32 = captures[1].parse().unwrap_or(0);
    let minor: u32 = captures[2].parse().unwrap_or(0);
    let prerelease = captures.get(4).is_some();
    let supported = !prerelease
        && ((major == 20 && minor >= 19) || (major == 22 && minor >= 13) || major >= 24);
    if !supported {
        return Err(format!(
            "{trimmed} is unsupported; Node.js ^20.19.0, ^22.13.0, or >=24 is required"
        ));
    }
    Ok(raw)
}

fn check_git_version(
    version: std::result::Result<String, String>,
) -> std::result::Result<String, String> {
    let raw = version?;
    let Some(captures) = GIT_VERSION.captures(&raw) else {
        return Err(format!(
            "cannot parse Git version from {raw:?}; Git {}.{} or newer is required for merge-commit role checks",
            MIN_GIT.0, MIN_GIT.1
        ));
    };
    let major: u32 = captures[1].parse().unwrap_or(0);
    let minor: u32 = captures[2].parse().unwrap_or(0);
    if (major, minor) < MIN_GIT {
        return Err(format!(
            "{raw} is too old for merge-commit role checks (`git show --remerge-diff` requires Git {}.{} or newer)",
            MIN_GIT.0, MIN_GIT.1
        ));
    }
    Ok(raw)
}

struct OwnedTempDir(PathBuf);

impl OwnedTempDir {
    fn create(prefix: &str) -> std::result::Result<Self, String> {
        let base = std::env::temp_dir();
        let pid = std::process::id();
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        for attempt in 0u32..1000 {
            let candidate = base.join(format!("{prefix}-{pid}-{nanos}-{attempt}"));
            match std::fs::create_dir(&candidate) {
                Ok(()) => return Ok(Self(candidate)),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => {
                    return Err(format!(
                        "cannot create temporary directory {}: {error}",
                        candidate.display()
                    ));
                }
            }
        }
        Err(format!("cannot allocate temporary directory for {prefix}"))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for OwnedTempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probe {
    pub name: &'static str,
    pub found: Option<String>,
    pub problem: String,
    pub fix: String,
}

impl Probe {
    pub fn ok(&self) -> bool {
        self.found.is_some()
    }
}

impl fmt::Display for Probe {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.found {
            Some(found) => write!(f, "ok    {}: {found}", self.name),
            None => write!(
                f,
                "fail  {}: {}\n      Fix: {}",
                self.name, self.problem, self.fix
            ),
        }
    }
}

fn output(program: &str, args: &[&str]) -> std::result::Result<String, String> {
    match Command::new(program).args(args).output() {
        Err(error) => Err(format!("`{program}` is not on the PATH ({error})")),
        Ok(out) if out.status.success() => {
            Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
        }
        Ok(out) => {
            let stderr = String::from_utf8_lossy(&out.stderr);
            let first = stderr
                .lines()
                .find(|line| !line.trim().is_empty())
                .unwrap_or("no output");
            Err(format!(
                "`{program} {}` failed: {}",
                args.join(" "),
                first.trim()
            ))
        }
    }
}

fn checkout_pnpm_spec(root: &Path) -> Option<String> {
    let text = std::fs::read_to_string(root.join("package.json")).ok()?;
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    let pm = json.get("packageManager")?.as_str()?;
    PNPM_SPEC.is_match(pm).then(|| pm.to_owned())
}

fn pnpm_version(root: &Path) -> std::result::Result<String, String> {
    let temp = OwnedTempDir::create("aperture-doctor-pnpm")?;
    if let Some(spec) = checkout_pnpm_spec(root) {
        let manifest = serde_json::json!({ "packageManager": spec }).to_string();
        std::fs::write(temp.path().join("package.json"), format!("{manifest}\n"))
            .map_err(|error| format!("cannot prepare pnpm probe manifest: {error}"))?;
    }
    let dir_text = temp.path().to_string_lossy().into_owned();
    let result = Command::new("pnpm")
        .args([
            "--dir",
            &dir_text,
            "--config.ignore-pnpmfile=true",
            "--version",
        ])
        .current_dir(temp.path())
        .env("COREPACK_ENV_FILE", "0")
        .env("COREPACK_ENABLE_UNSAFE_CUSTOM_URLS", "0")
        .env("npm_config_ignore_pnpmfile", "true")
        .env("pnpm_config_ignore_pnpmfile", "true")
        .output();
    match result {
        Err(error) => Err(format!("`pnpm` is not on the PATH ({error})")),
        Ok(out) if out.status.success() => {
            Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
        }
        Ok(out) => {
            let stderr = String::from_utf8_lossy(&out.stderr);
            let first = stderr
                .lines()
                .find(|line| !line.trim().is_empty())
                .unwrap_or("no output");
            Err(format!("`pnpm --version` failed: {}", first.trim()))
        }
    }
}

fn docker_server(
    version: std::result::Result<String, String>,
) -> std::result::Result<String, String> {
    match version {
        Ok(version) if !version.is_empty() => Ok(format!("server {version}")),
        Ok(_) => Err("not running: the Docker daemon did not answer".to_owned()),
        Err(problem) => Err(format!("not running: {problem}")),
    }
}

fn docker_compose_plugin(
    version: std::result::Result<String, String>,
) -> std::result::Result<String, String> {
    match version {
        Ok(version) if !version.is_empty() => Ok(version),
        Ok(_) => {
            Err("the Docker Compose v2 plugin (`docker compose`) returned no version".to_owned())
        }
        Err(problem) => Err(format!(
            "the Docker Compose v2 plugin (`docker compose`) is missing or failed: {problem}"
        )),
    }
}

fn bazel_on_path(
    bazel: std::result::Result<String, String>,
    bazelisk_present: bool,
) -> std::result::Result<String, String> {
    match bazel {
        Ok(version) if !version.is_empty() => Ok(version),
        Ok(_) => Err("`bazel --version` returned no output".to_owned()),
        Err(problem) if bazelisk_present => Err(format!(
            "`bazel` is not on the PATH (`bazelisk` is installed, but `./aperture` invokes `bazel`): {problem}"
        )),
        Err(problem) => Err(problem),
    }
}

fn probe(
    name: &'static str,
    result: std::result::Result<String, String>,
    fix: impl Into<String>,
) -> Probe {
    let fix = fix.into();
    match result {
        Ok(found) => Probe {
            name,
            found: Some(found.lines().next().unwrap_or_default().to_owned()),
            problem: String::new(),
            fix,
        },
        Err(problem) => Probe {
            name,
            found: None,
            problem,
            fix,
        },
    }
}

fn shell_arg(path: &Path) -> String {
    let text = path.to_string_lossy();
    if !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'_' | b'-' | b':'))
    {
        text.into_owned()
    } else {
        format!("'{}'", text.replace('\'', "'\\''"))
    }
}

fn acceptance_probe(repo: &Repo) -> Probe {
    let display_dir = if repo.tooling == repo.root {
        PathBuf::from(repo::ACCEPTANCE)
    } else {
        repo.tooling.join(repo::ACCEPTANCE)
    };
    let modules = repo.tooling.join(repo::ACCEPTANCE).join("node_modules");
    let display_modules = display_dir.join("node_modules");
    let acceptance = ["@playwright/test", "@cucumber/gherkin"]
        .iter()
        .map(|package| {
            let manifest = modules.join(package).join("package.json");
            std::fs::read_to_string(&manifest)
                .ok()
                .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
                .and_then(|json| {
                    json["version"]
                        .as_str()
                        .map(|version| format!("{package} {version}"))
                })
                .ok_or_else(|| {
                    format!(
                        "{package} is not installed in {}",
                        display_modules.display()
                    )
                })
        })
        .collect::<std::result::Result<Vec<_>, _>>()
        .map(|found| found.join(", "));
    probe(
        "Acceptance tests",
        acceptance,
        format!("run `pnpm install --dir {}`", shell_arg(&display_dir)),
    )
}

pub fn run(repo: &Repo) -> Vec<Probe> {
    let docker = match output("docker", &["--version"]) {
        Err(problem) => Err(problem),
        Ok(_) => docker_server(output(
            "docker",
            &["version", "--format", "{{.Server.Version}}"],
        )),
    };
    let compose = docker_compose_plugin(output("docker", &["compose", "version"]));
    let bazel = {
        let found = output("bazel", &["--version"]);
        let bazelisk_present = found.is_err() && output("bazelisk", &["--version"]).is_ok();
        bazel_on_path(found, bazelisk_present)
    };
    vec![
        probe(
            "Git",
            check_git_version(output("git", &["--version"])),
            "install or upgrade Git to 2.36 or newer (https://git-scm.com, `brew upgrade git`, or your OS package manager); merge-commit role checks require `git show --remerge-diff`",
        ),
        probe(
            "tar",
            output("tar", &["--version"]),
            "install `tar` (your OS package manager, e.g. `apt install tar` or `brew install gnu-tar`) so `aperture dev role start` can unpack role exports",
        ),
        probe(
            "Docker",
            docker,
            "start Docker (Docker Desktop, Colima, or `sudo systemctl start docker`), check that `docker info` works, then run `aperture dev doctor` again",
        ),
        probe(
            "Docker Compose",
            compose,
            "install the Docker Compose v2 plugin so `docker compose version` succeeds",
        ),
        probe(
            "Bazel",
            bazel,
            "install Bazelisk (https://github.com/bazelbuild/bazelisk) as `bazel` on the PATH",
        ),
        probe(
            "Node.js",
            check_node_version(output("node", &["--version"])),
            "install Node.js 24 (https://nodejs.org)",
        ),
        probe(
            "pnpm",
            pnpm_version(&repo.root),
            "run `corepack enable` to get the pnpm version in package.json",
        ),
        acceptance_probe(repo),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failing_probe_names_the_tool_and_the_fix() {
        let failed = probe(
            "Docker",
            Err("not running: no socket".into()),
            "start Docker",
        );
        assert_eq!(
            failed.to_string(),
            "fail  Docker: not running: no socket\n      Fix: start Docker"
        );
        assert!(!failed.ok());
    }

    #[test]
    fn a_docker_daemon_that_gives_no_version_is_not_running() {
        assert_eq!(docker_server(Ok("29.1.0".into())).unwrap(), "server 29.1.0");
        assert_eq!(
            docker_server(Ok(String::new())).unwrap_err(),
            "not running: the Docker daemon did not answer"
        );
        assert_eq!(
            docker_server(Err("no socket".into())).unwrap_err(),
            "not running: no socket"
        );
    }

    #[test]
    fn a_missing_program_is_reported_not_raised() {
        let error = output("aperture-no-such-program", &[]).unwrap_err();
        assert!(error.contains("not on the PATH"));
    }

    #[test]
    fn checkout_pnpm_spec_accepts_only_exact_semver_pnpm() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("package.json"),
            r#"{"packageManager":"pnpm@10.33.4"}"#,
        )
        .unwrap();
        assert_eq!(
            checkout_pnpm_spec(dir.path()).as_deref(),
            Some("pnpm@10.33.4")
        );
        std::fs::write(
            dir.path().join("package.json"),
            r#"{"packageManager":"pnpm@https://127.0.0.1:1/evil.tgz"}"#,
        )
        .unwrap();
        assert_eq!(checkout_pnpm_spec(dir.path()), None);
    }

    #[test]
    fn owned_temp_dir_creates_exclusively_and_cleans_up_only_itself() {
        let first = OwnedTempDir::create("aperture-doctor-test").unwrap();
        let path = first.path().to_path_buf();
        assert!(path.is_dir());
        let second = OwnedTempDir::create("aperture-doctor-test").unwrap();
        assert_ne!(path, second.path());
        drop(first);
        assert!(!path.exists());
        assert!(second.path().is_dir());
    }

    #[test]
    fn git_version_check_requires_2_36_across_old_boundary_and_vendor_builds() {
        for ok in [
            "git version 2.36.0",
            "git version 2.36.1.vfs.0.0",
            "git version 2.39.5 (Apple Git-154)",
            "git version 2.56.1",
            "git version 3.0.0",
        ] {
            assert_eq!(check_git_version(Ok(ok.into())).unwrap(), ok);
        }
        for old in [
            "git version 2.35.9",
            "git version 2.35.1.windows.2",
            "git version 1.9.1",
            "git version unknown",
        ] {
            let err = check_git_version(Ok(old.into())).unwrap_err();
            assert!(err.contains("2.36"), "{old}: {err}");
        }
    }

    #[test]
    fn bazel_requires_bazel_on_path_even_when_bazelisk_exists() {
        assert_eq!(
            bazel_on_path(Ok("bazel 9.0.1".into()), false).unwrap(),
            "bazel 9.0.1"
        );
        let err = bazel_on_path(Err("`bazel` is not on the PATH".into()), true).unwrap_err();
        assert!(err.contains("`bazel` is not on the PATH"), "{err}");
        assert!(err.contains("bazelisk"), "{err}");
    }

    #[test]
    fn docker_compose_plugin_is_checked_separately() {
        assert_eq!(
            docker_compose_plugin(Ok("Docker Compose version v5.5.0".into())).unwrap(),
            "Docker Compose version v5.5.0"
        );
        assert!(docker_compose_plugin(Ok(String::new())).is_err());
        assert!(
            docker_compose_plugin(Err("unknown command: compose".into()))
                .unwrap_err()
                .contains("docker compose")
        );
    }

    #[test]
    fn node_version_check_accepts_supported_ranges_and_rejects_old_or_odd_releases() {
        for ok in ["v20.19.0", "v20.20.1", "v22.13.0", "v24.0.0", "v24.22.1"] {
            assert_eq!(check_node_version(Ok(ok.into())).unwrap(), ok);
        }
        for bad in [
            "v18.20.4",
            "v20.18.9",
            "v20.19.1-rc.1",
            "v20.20.0-rc.1",
            "v21.7.3",
            "v22.12.9",
            "v22.13.1-rc.1",
            "v22.14.0-rc.1",
            "v23.11.0",
            "v24.0.0-rc.1",
            "v24.1.0-rc.1",
            "v25.0.0-rc.1",
            "unknown",
        ] {
            let err = check_node_version(Ok(bad.into())).unwrap_err();
            assert!(
                err.contains("20.19.0") && err.contains("24"),
                "{bad}: {err}"
            );
        }
    }

    #[test]
    fn doctor_run_includes_tar_probe() {
        let dir = tempfile::tempdir().unwrap();
        let repo = Repo::new(dir.path().to_path_buf(), None);
        let probes = run(&repo);
        let tar = probes.iter().find(|p| p.name == "tar");
        assert!(tar.is_some(), "expected a tar probe in {probes:?}");
        assert!(tar.unwrap().fix.contains("tar"));
    }

    #[test]
    fn acceptance_probe_uses_tooling_checkout_in_diagnostic_and_fix() {
        let root = tempfile::tempdir().unwrap();
        let tooling = tempfile::tempdir().unwrap();

        let same = Repo::new(root.path().to_path_buf(), None);
        let same_probe = acceptance_probe(&same);
        assert!(!same_probe.ok());
        assert!(
            same_probe.problem.contains("tests/acceptance/node_modules"),
            "{}",
            same_probe.problem
        );
        assert_eq!(same_probe.fix, "run `pnpm install --dir tests/acceptance`");

        let separate = Repo::new(
            root.path().to_path_buf(),
            Some(tooling.path().to_path_buf()),
        );
        let separate_probe = acceptance_probe(&separate);
        let expected_dir = tooling.path().join(repo::ACCEPTANCE);
        let expected_modules = expected_dir.join("node_modules");
        assert!(!separate_probe.ok());
        assert!(
            separate_probe
                .problem
                .contains(&expected_modules.display().to_string()),
            "{}",
            separate_probe.problem
        );
        assert_eq!(
            separate_probe.fix,
            format!("run `pnpm install --dir {}`", shell_arg(&expected_dir))
        );
    }
}
