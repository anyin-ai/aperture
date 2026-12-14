use std::path::{Path, PathBuf};
use std::process::ExitCode;

use aperture_delivery::check::{self, Checker};
use aperture_delivery::red::{self, Verdict};
use aperture_delivery::repo::{IsolatedMetadata, Repo};
use aperture_delivery::verify::{self, Scorecard, Status};
use aperture_delivery::{dependencies, doctor, packet, role, scaffold};
use clap::Subcommand;

#[derive(Debug, Subcommand)]
pub enum Spec {
    #[command(about = "Create the next numbered spec folder with spec.md and plan.md templates")]
    New { slug: String },
    #[command(
        about = "Check scenarios, glossary words, the scenario-trace and acceptance-integrity"
    )]
    Check {
        #[arg(help = "Spec numbers, slugs or folder names; every spec when none is given")]
        specs: Vec<String>,
        #[arg(long, help = "Check every spec")]
        all: bool,
        #[arg(
            long,
            value_name = "CHECK",
            help = "Report only these checks: spec-structure, glossary, scenario-trace, acceptance-integrity"
        )]
        only: Vec<String>,
    },
    #[command(about = "Prove the spec's acceptance tests RED and write acceptance.lock")]
    Lock {
        #[arg(required_unless_present = "all")]
        spec: Option<String>,
        #[arg(
            long,
            requires = "check",
            help = "Evaluate every spec for RED reuse or fresh proof"
        )]
        all: bool,
        #[arg(
            long,
            value_name = "REF",
            help = "The base whose product the tests run against, built by its ./aperture [default: the merge base with main]"
        )]
        base: Option<String>,
        #[arg(
            long,
            help = "Compare with the committed acceptance.lock instead of writing it"
        )]
        check: bool,
        #[arg(
            long,
            requires = "check",
            help = "Print specs needing fresh RED proof (one per line) without running Playwright"
        )]
        needs_fresh: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum Role {
    #[command(
        about = "Prepare a directory for one role's session and print the line to start it with"
    )]
    Start {
        role: String,
        spec: String,
        #[arg(
            long,
            value_name = "REF",
            help = "The commit to start from [default: origin/main or main]"
        )]
        base: Option<String>,
        #[arg(long, value_name = "DIR", help = "Where to create the directory")]
        dir: Option<PathBuf>,
        #[arg(
            long,
            value_name = "PATH",
            help = "Pinned executable built from --base to copy into a test-author export"
        )]
        product: Option<PathBuf>,
    },
    #[command(about = "Check the branch's commits against quality/roles.yaml")]
    Check {
        #[arg(
            long,
            value_name = "REF",
            help = "The branch the pull request goes into [default: origin/main or main]"
        )]
        base: Option<String>,
        #[arg(long, help = "Print the result as JSON")]
        json: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum Verify {
    #[command(about = "Merge every check's report into the spec's verification.json")]
    Spec {
        spec: String,
        #[arg(long, help = "Print verification.json")]
        json: bool,
        #[arg(long, help = "Print the review packet")]
        packet: bool,
        #[arg(
            long,
            value_name = "REF",
            help = "The branch the pull request goes into [default: origin/main or main]"
        )]
        base: Option<String>,
        #[arg(
            long,
            value_name = "DIR",
            help = "Where the reports are [default: reports/]"
        )]
        reports: Option<PathBuf>,
    },
    #[command(
        about = "Check the lockfiles against quality/dependencies.yaml: bans, one version per library, licences"
    )]
    Dependencies {
        #[arg(long, help = "Print the result as JSON")]
        json: bool,
    },
    #[command(about = "Run the anti-cheat scan on the branch")]
    Branch {
        #[arg(
            long,
            value_name = "REF",
            help = "The branch the pull request goes into [default: origin/main or main]"
        )]
        base: Option<String>,
        #[arg(long, help = "Print the result as JSON")]
        json: bool,
    },
}

pub enum Command {
    Spec(Spec),
    Role(Role),
    Verify(Verify),
    Doctor,
}

pub fn run(command: Command, tooling: &str) -> ExitCode {
    let tooling = (!tooling.is_empty()).then(|| PathBuf::from(tooling));
    let repo = std::env::current_dir()
        .map_err(|error| {
            aperture_delivery::Error::new(format!("cannot read the current directory: {error}"))
        })
        .and_then(|cwd| Repo::find(&cwd, tooling));
    let result = repo.and_then(|repo| {
        if repo.is_isolated() {
            let isolated = IsolatedMetadata::load(&repo)?;
            match command {
                Command::Spec(command @ (Spec::Check { .. } | Spec::Lock { .. })) => {
                    spec(&repo, command, Some(&isolated))
                }
                _ => Err(aperture_delivery::Error::new(format!(
                    "this directory is an isolated test-author export for spec {}; run only `aperture dev spec check` or `aperture dev spec lock` here",
                    isolated.spec
                ))),
            }
        } else {
            match command {
                Command::Spec(command) => spec(&repo, command, None),
                Command::Role(command) => role(&repo, command),
                Command::Verify(command) => verify(&repo, command),
                Command::Doctor => Ok(doctor(&repo)),
            }
        }
    });
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("aperture: {error}");
            ExitCode::FAILURE
        }
    }
}

type Outcome = aperture_delivery::Result<bool>;

fn spec(repo: &Repo, command: Spec, isolated: Option<&IsolatedMetadata>) -> Outcome {
    match command {
        Spec::New { slug } => {
            let dir = scaffold::new_spec(repo, &slug)?;
            println!("created {}/ with spec.md and plan.md", dir.dir());
            Ok(true)
        }
        Spec::Check { specs, all, only } => {
            for name in &only {
                if !check::CHECKS.contains(&name.as_str()) {
                    return Err(aperture_delivery::Error::new(format!(
                        "unknown check {name:?}: use one of {}",
                        check::CHECKS.join(", ")
                    )));
                }
            }
            let dirs = if let Some(isolated) = isolated {
                if all {
                    return Err(aperture_delivery::Error::new(format!(
                        "cannot run `spec check --all` inside an isolated test-author directory bound to spec {}",
                        isolated.spec
                    )));
                }
                if specs.is_empty() {
                    vec![repo.resolve(&isolated.spec)?]
                } else {
                    let resolved: Vec<_> = specs
                        .iter()
                        .map(|name| repo.resolve(name))
                        .collect::<aperture_delivery::Result<_>>()?;
                    for dir in &resolved {
                        if dir.name != isolated.spec {
                            return Err(aperture_delivery::Error::new(format!(
                                "this isolated test-author directory is bound to spec {}, not {}",
                                isolated.spec, dir.name
                            )));
                        }
                    }
                    resolved
                }
            } else if all || specs.is_empty() {
                repo.specs()?
            } else {
                specs
                    .iter()
                    .map(|name| repo.resolve(name))
                    .collect::<aperture_delivery::Result<_>>()?
            };
            let checker = Checker::new(repo)?;
            let mut clean = true;
            for dir in &dirs {
                let report = checker.check(dir)?.only(&only);
                println!(
                    "{}: state {}, {} scenarios, {} tests",
                    dir.dir(),
                    report.state,
                    report.scenarios,
                    report.tests
                );
                for finding in &report.findings {
                    println!("  {finding}");
                }
                clean &= report.findings.is_empty();
            }
            Ok(clean)
        }
        Spec::Lock {
            spec,
            all,
            base,
            check,
            needs_fresh,
        } => {
            if needs_fresh {
                if repo.is_isolated() {
                    return Err(aperture_delivery::Error::new(
                        "cannot run `spec lock --check --needs-fresh` inside an isolated test-author directory",
                    ));
                }
                let trusted_base =
                    aperture_delivery::git::trusted_base(&repo.root, base.as_deref())?
                        .ok_or_else(|| {
                            aperture_delivery::Error::new(
                                "no explicit --base and neither origin/main nor main exists; pass --base <ref>",
                            )
                        })?;
                let dirs = if all {
                    repo.specs()?
                } else {
                    vec![repo.resolve(spec.as_deref().unwrap_or_default())?]
                };
                for dir in dirs {
                    match red::assess_reuse(repo, &dir, Some(&trusted_base), None)? {
                        red::ReuseDecision::NotNeeded => {
                            eprintln!("Spec {} needs no RED proof yet.", dir.name);
                        }
                        red::ReuseDecision::Reusable { .. } => {
                            eprintln!(
                                "Spec {} reuses prior RED proof (trusted ancestry at merge base {trusted_base}, relevant inputs unchanged).",
                                dir.name
                            );
                        }
                        red::ReuseDecision::MissingRequired { reasons }
                        | red::ReuseDecision::NeedsFresh { reasons } => {
                            eprintln!(
                                "Spec {} requires fresh RED proof: {}",
                                dir.name,
                                reasons.join("; ")
                            );
                            println!("{}", dir.name);
                        }
                    }
                }
                return Ok(true);
            }
            let dirs = if all {
                repo.specs()?
            } else {
                vec![repo.resolve(spec.as_deref().unwrap_or_default())?]
            };
            let mut clean = true;
            for dir in dirs {
                let result = red::lock(repo, &dir, base.as_deref(), check)?;
                if let Some(product) = &result.product {
                    println!("{product}");
                }
                for outcome in &result.outcomes {
                    let label = match &outcome.verdict {
                        Verdict::Red => "RED",
                        Verdict::Passed => "PASSES",
                        Verdict::Skipped => "SKIPPED",
                        Verdict::NotAssertion { .. } | Verdict::OutsideSteps { .. } => {
                            "NOT AN ASSERTION"
                        }
                        Verdict::NeedsNothing { .. } => "FAILS TOO EARLY",
                    };
                    println!("{label:<16} {}  {}", outcome.file, outcome.title);
                }
                for finding in &result.findings {
                    println!("  {finding}");
                }
                match &result.lock {
                    Some(lock) if result.findings.is_empty() => {
                        if check {
                            println!(
                                "{} matches: {} tests RED at {}",
                                dir.lock(),
                                lock.tests.len(),
                                lock.base
                            );
                        } else {
                            println!(
                                "wrote {}: {} tests RED at {}",
                                dir.lock(),
                                lock.tests.len(),
                                lock.base
                            );
                        }
                    }
                    _ => {
                        if !check {
                            println!("no {} written", dir.lock());
                        }
                        clean = false;
                    }
                }
            }
            Ok(clean)
        }
    }
}

fn role(repo: &Repo, command: Role) -> Outcome {
    match command {
        Role::Start {
            role: name,
            spec,
            base,
            dir,
            product,
        } => {
            let spec = repo.resolve(&spec)?;
            let dir = dir.map(|path| absolute(repo, &path));
            let product = product.map(|path| absolute(repo, &path));
            let started =
                role::start(repo, &name, &spec, base.as_deref(), dir, product.as_deref())?;
            println!("Directory: {}", started.directory.display());
            for note in &started.notes {
                println!("{note}");
            }
            println!(
                "\nStart the agent in that directory with:\n\n{}",
                started.start_line
            );
            Ok(true)
        }
        Role::Check { base, json } => {
            let report = role::check(repo, base.as_deref())?;
            if json {
                println!("{}", to_json(&report)?);
            } else {
                match report.kind {
                    Some(kind) => println!("kind: {kind}"),
                    None => println!("kind: none"),
                }
                if let Some(spec) = &report.spec {
                    println!("spec: {spec}");
                }
                println!("commits: {}", report.commits);
                for finding in &report.findings {
                    println!("  {finding}");
                }
            }
            Ok(report.findings.is_empty())
        }
    }
}

fn to_json<T: serde::Serialize>(value: &T) -> aperture_delivery::Result<String> {
    serde_json::to_string_pretty(value)
        .map_err(|error| aperture_delivery::Error::new(error.to_string()))
}

fn print_scorecard(scorecard: &Scorecard) {
    if let Some(spec) = &scorecard.spec {
        println!("spec {spec}: {}", scorecard.status);
    }
    for entry in &scorecard.entries {
        println!(
            "{:<5} {:<21} {} (threshold: {}) route {}",
            entry.status, entry.check, entry.metric, entry.threshold, entry.route
        );
        if entry.status != Status::Pass {
            for line in &entry.evidence {
                println!("      {line}");
            }
            println!("      rerun: {}", entry.rerun);
        }
    }
}

fn load_cached_scorecard(
    repo: &Repo,
    dir: &aperture_delivery::repo::SpecDir,
    base: &str,
    show_packet: bool,
    json: bool,
    explicit_reports: bool,
) -> aperture_delivery::Result<Option<Scorecard>> {
    if !show_packet || json || explicit_reports {
        return Ok(None);
    }
    match Scorecard::load(repo, dir)? {
        Some(existing) => match existing.staleness(repo, dir, base)? {
            None => Ok(Some(existing)),
            Some(stale) => {
                eprintln!("{stale}");
                Ok(None)
            }
        },
        None => Ok(None),
    }
}

fn verify(repo: &Repo, command: Verify) -> Outcome {
    match command {
        Verify::Spec {
            spec,
            json,
            packet: show_packet,
            base,
            reports,
        } => {
            let dir = repo.resolve(&spec)?;
            let explicit_reports = reports.is_some();
            let options =
                verify::Options::new(repo, base, reports.map(|path| absolute(repo, &path)));
            let base = aperture_delivery::git::merge_base(&repo.root, options.base.as_deref())?;
            let existing =
                load_cached_scorecard(repo, &dir, &base, show_packet, json, explicit_reports)?;
            let scorecard = match existing {
                Some(existing) => existing,
                None => {
                    let scorecard = verify::spec(repo, &dir, &options)?;
                    scorecard.write(repo, &dir)?;
                    scorecard
                }
            };
            if show_packet {
                print!("{}", packet::render(repo, &dir, &scorecard, &base)?);
            } else if json {
                println!("{}", to_json(&scorecard)?);
            } else {
                print_scorecard(&scorecard);
                println!("wrote {}", Scorecard::path(&dir));
            }
            Ok(scorecard.status != Status::Fail)
        }
        Verify::Dependencies { json } => {
            let problems = dependencies::check(repo)?;
            let errors = problems
                .iter()
                .filter(|problem| problem.level == dependencies::Level::Error)
                .count();
            if json {
                println!("{}", to_json(&problems)?);
            } else {
                for problem in &problems {
                    println!("{problem}");
                }
                println!(
                    "{errors} errors, {} warnings in {}",
                    problems.len() - errors,
                    dependencies::lockfiles(&repo.root).join(", ")
                );
            }
            Ok(errors == 0)
        }
        Verify::Branch { base, json } => {
            let options = verify::Options::new(repo, base, None);
            let scorecard = verify::branch(repo, &options)?;
            if json {
                println!("{}", to_json(&scorecard)?);
            } else {
                print_scorecard(&scorecard);
            }
            Ok(scorecard.status != Status::Fail)
        }
    }
}

fn absolute(repo: &Repo, path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().map_or_else(|_| repo.root.join(path), |cwd| cwd.join(path))
    }
}

fn doctor(repo: &Repo) -> bool {
    let probes = doctor::run(repo);
    for probe in &probes {
        println!("{probe}");
    }
    let missing: Vec<&str> = probes
        .iter()
        .filter(|probe| !probe.ok())
        .map(|probe| probe.name)
        .collect();
    if missing.is_empty() {
        println!("\nEverything the delivery tools need is here.");
        true
    } else {
        println!("\nMissing or not working: {}", missing.join(", "));
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aperture_delivery::repo::SpecDir;

    #[test]
    fn explicit_reports_skips_reading_malformed_cached_scorecard() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("specs/013-approved-only")).unwrap();
        std::fs::write(
            root.join("specs/013-approved-only/verification.json"),
            "{not valid json",
        )
        .unwrap();
        let repo = Repo::new(root.to_path_buf(), None);
        let spec = SpecDir::parse("013-approved-only").unwrap();

        // Explicit --reports skips cache read entirely (even when cache is malformed)
        assert!(
            load_cached_scorecard(&repo, &spec, "base", true, false, true)
                .unwrap()
                .is_none()
        );
        // Non-packet or --json rebuilds also skip cache read
        assert!(
            load_cached_scorecard(&repo, &spec, "base", false, false, false)
                .unwrap()
                .is_none()
        );
        assert!(
            load_cached_scorecard(&repo, &spec, "base", true, true, false)
                .unwrap()
                .is_none()
        );
        // Ordinary no-override --packet path still surfaces malformed cache errors
        let err = load_cached_scorecard(&repo, &spec, "base", true, false, false).unwrap_err();
        assert!(err.to_string().contains("verification.json"), "{err}");
    }
}
