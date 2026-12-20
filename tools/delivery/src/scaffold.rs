use std::fs::File;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use tempfile::TempDir;

use crate::error::{Error, Result};
use crate::repo::{Repo, SPECS, SpecDir};
use crate::rules::ReviewRules;

static SLUG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$").unwrap());

const SCENARIO: &str = "```gherkin
@AC-1 @persona-developer
Scenario: <one example, in the words of docs/glossary.md>
  Given <the state before, as a person would see it>
  When <the one thing the persona does>
  Then <what a person can observe: screen text, a status, an event, a journal entry>
```";

pub fn new_spec(repo: &Repo, slug: &str) -> Result<SpecDir> {
    new_spec_with(repo, slug, crate::error::write)
}

fn new_spec_with(
    repo: &Repo,
    slug: &str,
    write_file: impl Fn(&Path, &str) -> Result<()>,
) -> Result<SpecDir> {
    if !SLUG.is_match(slug) {
        return Err(Error::new(format!(
            "{slug:?} is not a slug: use lowercase words joined by hyphens, like brand-catalog"
        )));
    }
    let layout = ReviewRules::load(&repo.tooling)?.spec_layout;
    let specs_dir = repo.path(SPECS);
    let _lock = lock_allocation(&specs_dir)?;
    let specs = repo.specs()?;
    if let Some(existing) = specs.iter().find(|spec| spec.slug == slug) {
        return Err(Error::new(format!(
            "{SPECS}/{} already exists",
            existing.name
        )));
    }
    let next = specs
        .iter()
        .filter_map(|spec| spec.number.parse::<u32>().ok())
        .max()
        .map_or(1, |number| number + 1);
    let name = format!("{next:03}-{slug}");
    let dir =
        SpecDir::parse(&name).ok_or_else(|| Error::new(format!("cannot name a spec {name:?}")))?;
    let title = title(&dir);
    let staging = tempfile::Builder::new()
        .prefix(".new-spec-")
        .tempdir_in(&specs_dir)
        .map_err(|error| Error::io(&specs_dir, &error))?;
    write_file(
        &staging.path().join("spec.md"),
        &spec_template(&title, &layout.spec_headings),
    )?;
    write_file(
        &staging.path().join("plan.md"),
        &plan_template(&title, &layout.plan_headings),
    )?;
    publish_dir(staging, &repo.path(&dir.dir()), &dir.name)?;
    Ok(dir)
}

#[cfg(unix)]
fn lock_allocation(specs_dir: &Path) -> Result<File> {
    std::fs::create_dir_all(specs_dir).map_err(|error| Error::io(specs_dir, &error))?;
    let file = File::open(specs_dir).map_err(|error| Error::io(specs_dir, &error))?;
    file.lock().map_err(|error| Error::io(specs_dir, &error))?;
    Ok(file)
}

#[cfg(not(unix))]
fn lock_allocation(specs_dir: &Path) -> Result<File> {
    use std::fs::OpenOptions;
    use std::path::PathBuf;

    use sha2::{Digest, Sha256};

    std::fs::create_dir_all(specs_dir).map_err(|error| Error::io(specs_dir, &error))?;
    let canonical = std::fs::canonicalize(specs_dir).unwrap_or_else(|_| PathBuf::from(specs_dir));
    let digest: String = Sha256::digest(canonical.as_os_str().as_encoded_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let lock_path = std::env::temp_dir().join(format!("aperture-spec-new-{digest}.lock"));
    let file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(&lock_path)
        .map_err(|error| Error::io(&lock_path, &error))?;
    file.lock().map_err(|error| Error::io(&lock_path, &error))?;
    Ok(file)
}

fn publish_dir(staging: TempDir, target: &Path, spec_name: &str) -> Result<()> {
    if target.symlink_metadata().is_ok() {
        return Err(Error::new(format!("{SPECS}/{spec_name} already exists")));
    }
    std::fs::rename(staging.path(), target).map_err(|error| Error::io(target, &error))?;
    drop(staging);
    Ok(())
}

pub fn title(dir: &SpecDir) -> String {
    let words = dir.slug.replace('-', " ");
    let mut chars = words.chars();
    let capitalised = chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect::<String>())
        .unwrap_or_default();
    format!("{}. {capitalised}", dir.number)
}

fn spec_body(heading: &str) -> String {
    match heading {
        "Outcome" => {
            "<What a person can do once this is delivered, and for which personas.>".to_owned()
        }
        "Risk tier" => "Tier 1.".to_owned(),
        "Scope" | "Non-goals" => "- <item>".to_owned(),
        "Supersedes" | "Open questions" => "None.".to_owned(),
        "Scenarios" => SCENARIO.to_owned(),
        _ => format!("<{heading}>"),
    }
}

fn plan_body(heading: &str) -> String {
    match heading {
        "What enters" => {
            "| Kind | Enters |\n|---|---|\n| <kind> | `<path or command>` |".to_owned()
        }
        "Verify before implementing" => {
            "| Claim | If false |\n|---|---|\n| <claim> | <fallback> |".to_owned()
        }
        "Order of work" => "1. <step>".to_owned(),
        _ => format!("<{heading}>"),
    }
}

pub fn spec_template(title: &str, headings: &[String]) -> String {
    let mut out = format!("# {title}\n");
    for heading in headings {
        out.push_str(&format!("\n## {heading}\n\n{}\n", spec_body(heading)));
    }
    out
}

pub fn plan_template(title: &str, headings: &[String]) -> String {
    let mut out = format!("# {title}: plan\n");
    for heading in headings {
        out.push_str(&format!("\n## {heading}\n\n{}\n", plan_body(heading)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_is_the_number_and_the_slug_in_words() {
        assert_eq!(
            title(&SpecDir::parse("006-brand-catalog").unwrap()),
            "006. Brand catalog"
        );
    }

    #[test]
    fn the_template_has_every_heading_in_order() {
        let headings: Vec<String> = ["Outcome", "Risk tier", "Scenarios"]
            .map(String::from)
            .into();
        let text = spec_template("006. Brand catalog", &headings);
        let found: Vec<String> = crate::markdown::sections(&text)
            .into_iter()
            .map(|s| s.title)
            .collect();
        assert_eq!(found, headings);
        assert!(text.contains("@AC-1 @persona-developer"));
    }

    #[test]
    fn slugs_are_lowercase_words_joined_by_hyphens() {
        assert!(SLUG.is_match("brand-catalog"));
        for bad in ["Brand", "brand_catalog", "-brand", "brand-", "006-brand"] {
            assert!(!SLUG.is_match(bad), "{bad}");
        }
    }

    fn test_repo() -> (TempDir, Repo) {
        let temp = TempDir::new().unwrap();
        std::fs::create_dir_all(temp.path().join(SPECS)).unwrap();
        crate::error::write(
            &temp.path().join(crate::rules::REVIEW_RULES),
            "spec_layout:\n  spec_headings:\n    - Outcome\n    - Risk tier\n    - Scenarios\n  plan_headings:\n    - What enters\n    - Order of work\nscenario_tags: []\nobservable: []\nbanned_phrases: []\nrisk_rules: []\nanti_cheat:\n  code_extensions: []\n  test_paths: []\n  rules: []\n",
        )
        .unwrap();
        let repo = Repo::new(temp.path().to_path_buf(), None);
        (temp, repo)
    }

    #[test]
    fn concurrent_new_spec_calls_allocate_unique_numbers() {
        let (_temp, repo) = test_repo();
        let slugs = ["alpha", "beta", "gamma", "delta"];
        let barrier = std::sync::Barrier::new(slugs.len());
        let created: Vec<SpecDir> = std::thread::scope(|scope| {
            let handles: Vec<_> = slugs
                .iter()
                .map(|slug| {
                    let repo = &repo;
                    let barrier = &barrier;
                    scope.spawn(move || {
                        barrier.wait();
                        new_spec(repo, slug).unwrap()
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|handle| handle.join().unwrap())
                .collect()
        });
        let mut numbers: Vec<String> = created.iter().map(|spec| spec.number.clone()).collect();
        numbers.sort();
        assert_eq!(numbers, vec!["001", "002", "003", "004"]);
        for spec in &created {
            assert!(repo.path(&spec.spec()).is_file());
            assert!(repo.path(&spec.plan()).is_file());
        }
    }

    #[test]
    fn write_failure_leaves_no_incomplete_spec_and_allows_retry() {
        let (_temp, repo) = test_repo();
        let err = new_spec_with(&repo, "brand-catalog", |path, contents| {
            if path.file_name().and_then(|name| name.to_str()) == Some("plan.md") {
                return Err(Error::new("simulated plan write failure"));
            }
            crate::error::write(path, contents)
        })
        .unwrap_err();
        assert!(err.0.contains("simulated plan write failure"));
        assert!(repo.specs().unwrap().is_empty());
        let entries: Vec<_> = std::fs::read_dir(repo.path(SPECS))
            .unwrap()
            .collect::<std::result::Result<Vec<_>, _>>()
            .unwrap();
        assert!(entries.is_empty());

        let created = new_spec(&repo, "brand-catalog").unwrap();
        assert_eq!(created.name, "001-brand-catalog");
        assert!(repo.path(&created.spec()).is_file());
        assert!(repo.path(&created.plan()).is_file());
    }

    #[test]
    fn publish_dir_does_not_overwrite_an_existing_empty_directory() {
        let temp = TempDir::new().unwrap();
        let target = temp.path().join("001-existing");
        std::fs::create_dir(&target).unwrap();
        let staging = tempfile::Builder::new()
            .prefix(".new-spec-")
            .tempdir_in(temp.path())
            .unwrap();
        crate::error::write(&staging.path().join("spec.md"), "new").unwrap();

        let err = publish_dir(staging, &target, "001-existing").unwrap_err();
        assert!(err.0.contains("already exists"));
        assert!(!target.join("spec.md").exists());
    }
}
