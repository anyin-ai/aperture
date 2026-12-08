use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::Deserialize;

const COMPOSE_FILE: &str = "deploy/compose/compose.yaml";
const ENV_FILE: &str = "deploy/config/.env";
const IMAGES: [&str; 2] = ["//services/core-api:image_load", "//apps/web:image_load"];

#[derive(Debug)]
pub struct StackError(pub String);

impl fmt::Display for StackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for StackError {}

type Result<T> = std::result::Result<T, StackError>;

pub struct Stack {
    root: PathBuf,
    edge_port: u16,
    verbose: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ServiceStatus {
    pub service: String,
    pub status: String,
}

#[derive(Debug, Deserialize)]
struct PsEntry {
    #[serde(rename = "Service")]
    service: String,
    #[serde(rename = "State")]
    state: String,
    #[serde(rename = "Health", default)]
    health: String,
}

pub fn find_root(start: &Path) -> Result<PathBuf> {
    start
        .ancestors()
        .find(|dir| dir.join("MODULE.bazel").is_file() && dir.join(COMPOSE_FILE).is_file())
        .map(Path::to_path_buf)
        .ok_or_else(|| {
            StackError(format!(
                "not inside an Aperture checkout: no {COMPOSE_FILE} in {} or above",
                start.display()
            ))
        })
}

impl Stack {
    pub fn new(root: PathBuf, edge_port: u16, verbose: bool) -> Self {
        Self {
            root,
            edge_port,
            verbose,
        }
    }

    pub fn up(&self) -> Result<()> {
        self.check_edge_port()?;
        self.ensure_env_file()?;
        for target in IMAGES {
            let mut bazel = Command::new("bazel");
            bazel.arg("run").arg(target);
            self.run(bazel, "bazel run")?;
        }
        let mut up = self.compose();
        up.args(["up", "--detach", "--wait", "--wait-timeout", "300"]);
        self.run(up, "docker compose up")?;
        println!(
            "Aperture is running at http://localhost:{}/",
            self.edge_port
        );
        Ok(())
    }

    pub fn down(&self) -> Result<()> {
        self.ensure_env_file()?;
        let mut down = self.compose();
        down.args(["down", "--remove-orphans"]);
        self.run(down, "docker compose down")
    }

    pub fn logs(&self, service: &str, follow: bool) -> Result<()> {
        self.ensure_env_file()?;
        let mut logs = self.compose();
        logs.args(["logs", "--no-color"]);
        if follow {
            logs.arg("--follow");
        }
        logs.arg(service);
        self.run(logs, "docker compose logs")
    }

    pub fn status(&self) -> Result<Vec<ServiceStatus>> {
        self.ensure_env_file()?;
        let mut services = self.compose();
        services.args(["config", "--services"]);
        let services = self.output(services, "docker compose config")?;
        let mut ps = self.compose();
        ps.args(["ps", "--all", "--format", "json"]);
        let entries = parse_ps(&self.output(ps, "docker compose ps")?)?;
        Ok(services
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|service| ServiceStatus {
                service: service.trim().to_owned(),
                status: describe(entries.iter().find(|entry| entry.service == service.trim())),
            })
            .collect())
    }

    fn check_edge_port(&self) -> Result<()> {
        if TcpListener::bind(("0.0.0.0", self.edge_port)).is_ok() {
            return Ok(());
        }
        let mut published = self.compose();
        published
            .args(["port", "traefik", "80"])
            .current_dir(&self.root)
            .stderr(Stdio::null());
        let edge_is_ours = published.output().is_ok_and(|output| {
            publishes_port(&String::from_utf8_lossy(&output.stdout), self.edge_port)
        });
        if edge_is_ours {
            return Ok(());
        }
        Err(StackError(format!(
            "port {port} is already in use by another program. Free port {port}, or choose \
             another edge port with --edge-port or APERTURE_EDGE_PORT.",
            port = self.edge_port
        )))
    }

    fn ensure_env_file(&self) -> Result<()> {
        let path = self.root.join(ENV_FILE);
        if path.is_file() {
            return Ok(());
        }
        let mut bytes = [0u8; 24];
        getrandom::fill(&mut bytes)
            .map_err(|error| StackError(format!("cannot generate a password: {error}")))?;
        let password: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        write_private(&path, &format!("POSTGRES_PASSWORD={password}\n"))
            .map_err(|error| StackError(format!("cannot write {}: {error}", path.display())))
    }

    fn compose(&self) -> Command {
        let mut command = Command::new("docker");
        command
            .arg("compose")
            .arg("--file")
            .arg(self.root.join(COMPOSE_FILE))
            .arg("--env-file")
            .arg(self.root.join(ENV_FILE))
            .env("APERTURE_EDGE_PORT", self.edge_port.to_string());
        command
    }

    fn run(&self, mut command: Command, what: &str) -> Result<()> {
        command.current_dir(&self.root);
        self.trace(&command);
        let status = command
            .status()
            .map_err(|error| StackError(format!("cannot run {what}: {error}")))?;
        if status.success() {
            Ok(())
        } else {
            Err(StackError(format!("{what} failed ({status})")))
        }
    }

    fn output(&self, mut command: Command, what: &str) -> Result<String> {
        command.current_dir(&self.root).stderr(Stdio::inherit());
        self.trace(&command);
        let output = command
            .output()
            .map_err(|error| StackError(format!("cannot run {what}: {error}")))?;
        if !output.status.success() {
            return Err(StackError(format!("{what} failed ({})", output.status)));
        }
        String::from_utf8(output.stdout)
            .map_err(|error| StackError(format!("{what} printed invalid UTF-8: {error}")))
    }

    fn trace(&self, command: &Command) {
        if self.verbose {
            let args: Vec<_> = command
                .get_args()
                .map(|arg| arg.to_string_lossy())
                .collect();
            let _ = writeln!(
                io::stderr(),
                "+ {} {}",
                command.get_program().to_string_lossy(),
                args.join(" ")
            );
        }
    }
}

fn publishes_port(output: &str, port: u16) -> bool {
    output
        .lines()
        .filter_map(|line| line.trim().rsplit_once(':'))
        .any(|(_, published)| published.parse() == Ok(port))
}

fn parse_ps(output: &str) -> Result<Vec<PsEntry>> {
    let trimmed = output.trim();
    if trimmed.starts_with('[') {
        return serde_json::from_str(trimmed)
            .map_err(|error| StackError(format!("cannot read docker compose ps: {error}")));
    }
    trimmed
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            serde_json::from_str(line)
                .map_err(|error| StackError(format!("cannot read docker compose ps: {error}")))
        })
        .collect()
}

fn describe(entry: Option<&PsEntry>) -> String {
    match entry {
        None => "not created".to_owned(),
        Some(entry) if entry.state != "running" => entry.state.clone(),
        Some(entry) if entry.health.is_empty() => "running".to_owned(),
        Some(entry) => entry.health.clone(),
    }
}

#[cfg(unix)]
fn write_private(path: &Path, contents: &str) -> io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    file.write_all(contents.as_bytes())
}

#[cfg(not(unix))]
fn write_private(path: &Path, contents: &str) -> io::Result<()> {
    fs::write(path, contents)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_edge_is_ours_only_when_traefik_publishes_that_port() {
        assert!(publishes_port("0.0.0.0:18080\n", 18080));
        assert!(publishes_port("[::]:8080\n", 8080));
        assert!(!publishes_port("0.0.0.0:18080\n", 8080));
        assert!(!publishes_port("", 8080));
    }

    #[test]
    fn reads_json_lines_from_docker_compose_ps() {
        let output = concat!(
            r#"{"Service":"postgres","State":"running","Health":"healthy"}"#,
            "\n",
            r#"{"Service":"web","State":"exited","Health":""}"#,
            "\n"
        );
        let entries = parse_ps(output).unwrap();
        assert_eq!(describe(entries.first()), "healthy");
        assert_eq!(describe(entries.get(1)), "exited");
    }

    #[test]
    fn reads_a_json_array_from_docker_compose_ps() {
        let entries = parse_ps(r#"[{"Service":"traefik","State":"running"}]"#).unwrap();
        assert_eq!(describe(entries.first()), "running");
    }

    #[test]
    fn a_service_without_a_container_is_not_created() {
        assert_eq!(describe(None), "not created");
    }

    #[test]
    fn finds_the_checkout_root_from_a_subdirectory() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("MODULE.bazel"), "").unwrap();
        fs::create_dir_all(dir.path().join("deploy/compose")).unwrap();
        fs::write(dir.path().join(COMPOSE_FILE), "").unwrap();
        let nested = dir.path().join("apps/cli");
        fs::create_dir_all(&nested).unwrap();
        assert_eq!(find_root(&nested).unwrap(), dir.path());
    }

    #[test]
    fn outside_a_checkout_names_the_compose_file() {
        let dir = tempfile::tempdir().unwrap();
        let error = find_root(dir.path()).unwrap_err();
        assert!(error.0.contains(COMPOSE_FILE), "{error}");
    }
}
