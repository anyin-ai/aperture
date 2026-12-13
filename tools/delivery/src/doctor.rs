use std::fmt;
use std::process::Command;

use crate::repo::{self, Repo};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probe {
    pub name: &'static str,
    pub found: Option<String>,
    pub problem: String,
    pub fix: &'static str,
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

fn pnpm_version() -> std::result::Result<String, String> {
    let empty = std::env::temp_dir().join(format!("aperture-doctor-pnpm-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&empty);
    std::fs::create_dir_all(&empty)
        .map_err(|error| format!("cannot prepare empty pnpm probe dir: {error}"))?;
    let empty_text = empty.to_string_lossy().into_owned();
    let result = Command::new("pnpm")
        .args([
            "--dir",
            &empty_text,
            "--config.ignore-pnpmfile=true",
            "--config.manage-package-manager-versions=false",
            "--version",
        ])
        .env("npm_config_ignore_pnpmfile", "true")
        .env("pnpm_config_ignore_pnpmfile", "true")
        .env("npm_config_manage_package_manager_versions", "false")
        .env("pnpm_config_manage_package_manager_versions", "false")
        .output();
    let _ = std::fs::remove_dir_all(&empty);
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

fn probe(
    name: &'static str,
    result: std::result::Result<String, String>,
    fix: &'static str,
) -> Probe {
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

pub fn run(repo: &Repo) -> Vec<Probe> {
    let docker = match output("docker", &["--version"]) {
        Err(problem) => Err(problem),
        Ok(_) => docker_server(output(
            "docker",
            &["version", "--format", "{{.Server.Version}}"],
        )),
    };
    let bazel = output("bazel", &["--version"]).or_else(|_| output("bazelisk", &["--version"]));
    let modules = repo.tooling.join(repo::ACCEPTANCE).join("node_modules");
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
                        "{package} is not installed in {}/node_modules",
                        repo::ACCEPTANCE
                    )
                })
        })
        .collect::<std::result::Result<Vec<_>, _>>()
        .map(|found| found.join(", "));
    vec![
        probe(
            "Git",
            output("git", &["--version"]),
            "install Git from https://git-scm.com",
        ),
        probe(
            "Docker",
            docker,
            "start Docker (Docker Desktop, Colima, or `sudo systemctl start docker`), check that `docker info` works, then run `aperture dev doctor` again",
        ),
        probe(
            "Bazel",
            bazel,
            "install Bazelisk (https://github.com/bazelbuild/bazelisk) as `bazel` on the PATH",
        ),
        probe(
            "Node.js",
            output("node", &["--version"]),
            "install Node.js 24 (https://nodejs.org)",
        ),
        probe(
            "pnpm",
            pnpm_version(),
            "run `corepack enable` to get the pnpm version in package.json",
        ),
        probe(
            "Acceptance tests",
            acceptance,
            "run `pnpm install --dir tests/acceptance`",
        ),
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
}
