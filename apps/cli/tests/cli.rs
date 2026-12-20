use std::fs;
use std::net::TcpListener;
use std::path::Path;

use assert_cmd::Command;

fn aperture(home: &Path) -> Command {
    let binary = fs::canonicalize(env!("CARGO_BIN_EXE_aperture")).unwrap();
    let mut command = Command::new(binary);
    command
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("HOME", home);
    command
}

fn checkout() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("MODULE.bazel"), "").unwrap();
    fs::create_dir_all(dir.path().join("deploy/compose")).unwrap();
    fs::create_dir_all(dir.path().join("deploy/config")).unwrap();
    fs::write(
        dir.path().join("deploy/compose/compose.yaml"),
        "name: aperture-cli-test\nservices: {}\n",
    )
    .unwrap();
    dir
}

fn stderr(output: &std::process::Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn help_lists_the_dev_commands() {
    let home = tempfile::tempdir().unwrap();
    let output = aperture(home.path())
        .args(["dev", "--help"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let help = String::from_utf8_lossy(&output.stdout);
    for command in ["up", "down", "status", "logs"] {
        assert!(help.contains(command), "{command} missing from:\n{help}");
    }
}

#[test]
fn the_delivery_commands_exist_only_in_development_builds() {
    let home = tempfile::tempdir().unwrap();
    let output = aperture(home.path())
        .args(["dev", "--help"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let help = String::from_utf8_lossy(&output.stdout);
    let listed: Vec<&str> = help
        .lines()
        .filter_map(|line| line.strip_prefix("  ")?.split_whitespace().next())
        .collect();
    for command in ["spec", "role", "verify", "doctor"] {
        assert_eq!(
            listed.contains(&command),
            cfg!(feature = "development"),
            "{command} in:\n{help}"
        );
    }
}

#[test]
fn an_unknown_aperture_variable_fails_with_its_name() {
    let home = tempfile::tempdir().unwrap();
    let output = aperture(home.path())
        .env("APERTURE_EDGE_PROT", "9000")
        .args(["dev", "status"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("APERTURE_EDGE_PROT"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn an_unknown_key_in_the_config_file_fails() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join(".config/aperture");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("cli.yaml"), "edge:\n  prot: 9000\n").unwrap();
    let output = aperture(home.path())
        .args(["dev", "status"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("edge.prot"), "{}", stderr(&output));
}

#[test]
fn up_names_the_edge_port_when_another_program_holds_it() {
    let home = tempfile::tempdir().unwrap();
    let checkout = checkout();
    let listener = TcpListener::bind(("0.0.0.0", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let output = aperture(home.path())
        .current_dir(checkout.path())
        .env("APERTURE_EDGE_PORT", port.to_string())
        .args(["dev", "up"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains(&format!("port {port}")),
        "{}",
        stderr(&output)
    );
    assert!(!checkout.path().join("deploy/config/.env").exists());
}

#[test]
fn outside_a_checkout_says_so() {
    let home = tempfile::tempdir().unwrap();
    let output = aperture(home.path())
        .current_dir(home.path())
        .args(["dev", "status"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("not inside an Aperture checkout"),
        "{}",
        stderr(&output)
    );
}

#[cfg(feature = "development")]
#[test]
fn verify_spec_rejects_conflicting_json_and_packet_flags() {
    let home = tempfile::tempdir().unwrap();
    let output = aperture(home.path())
        .args(["dev", "verify", "spec", "001", "--json", "--packet"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    let err = stderr(&output);
    assert!(err.contains("--json") && err.contains("--packet"), "{err}");
}
