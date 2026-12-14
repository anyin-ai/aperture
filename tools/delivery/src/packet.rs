use std::fmt::Write as _;
use std::sync::LazyLock;

use regex::Regex;

use crate::error::{Error, Result};
use crate::git;
use crate::markdown;
use crate::repo::{Repo, SpecDir};
use crate::rules::{Globs, ReviewRules};
use crate::spec::SpecDoc;
use crate::verify::{self, Scorecard, Status};

static NUMBERED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*(\d+)\.\s+([^:]+):").unwrap());

pub fn sections(agents: &str) -> Result<Vec<String>> {
    let lines: Vec<&str> = agents.lines().collect();
    let titles = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.to_lowercase().contains("review packet"))
        .map(|(start, _)| numbered_list(&lines[start + 1..]))
        .find(|titles| !titles.is_empty())
        .unwrap_or_default();
    if titles.len() != 8 {
        return Err(Error::new(format!(
            "AGENTS.md lists {} review-packet sections after \"review packet\"; the packet needs eight",
            titles.len()
        )));
    }
    Ok(titles)
}

fn numbered_list(lines: &[&str]) -> Vec<String> {
    let mut titles = Vec::new();
    for line in lines {
        match NUMBERED.captures(line) {
            Some(captures) if captures[1].parse::<usize>().ok() == Some(titles.len() + 1) => {
                titles.push(captures[2].trim().to_owned());
            }
            _ if titles.is_empty() && line.trim().is_empty() => {}
            _ => break,
        }
    }
    titles
}

fn is_none(text: &str) -> bool {
    let trimmed = text.trim().trim_end_matches('.').trim().to_lowercase();
    trimmed.is_empty() || trimmed == "none"
}

fn written_section(verification: &str, index: usize, title: &str) -> Option<String> {
    let numbered = format!("{}. {title}", index + 1);
    markdown::section(verification, title)
        .or_else(|| markdown::section(verification, &numbered))
        .map(|section| section.body.trim().to_owned())
        .filter(|body| !body.is_empty())
}

pub fn render(repo: &Repo, spec: &SpecDir, scorecard: &Scorecard, base: &str) -> Result<String> {
    let titles = sections(&crate::error::read(&repo.path("AGENTS.md"))?)?;
    let doc = SpecDoc::load(repo, spec)?;
    let verification_path = repo.path(&spec.verification());
    let verification = verification_path
        .is_file()
        .then(|| crate::error::read(&verification_path))
        .transpose()?
        .unwrap_or_default();
    let written = |index: usize, title: &str| written_section(&verification, index, title);
    let mut out = format!("# Review packet: spec {}\n", spec.name);
    for (index, title) in titles.iter().enumerate() {
        let _ = write!(out, "\n## {}. {title}\n\n", index + 1);
        let body = match index {
            0 => outcome(&doc, scorecard, written(index, title), &verification),
            1 => evidence(&doc, scorecard, written(index, title)),
            2 => written(index, title).unwrap_or_else(|| {
                format!(
                    "```bash\naperture dev spec check {name}\naperture dev verify spec {name} --packet\n```",
                    name = spec.name
                )
            }),
            3 | 4 => written(index, title)
                .unwrap_or_else(|| "None recorded in verification.md.".to_owned()),
            5 => not_verified(scorecard, written(index, title)),
            6 => where_to_read(repo, base, &scorecard.commit, written(index, title))?,
            _ => scorecard_table(scorecard, written(index, title)),
        };
        out.push_str(body.trim_end());
        out.push('\n');
    }
    Ok(out)
}

fn written_revision(verification: &str) -> Option<String> {
    match crate::role::verified_commit(verification) {
        crate::role::VerifiedCommit::Named(rev) => Some(rev),
        crate::role::VerifiedCommit::Malformed(_)
        | crate::role::VerifiedCommit::Ambiguous(_)
        | crate::role::VerifiedCommit::Missing => None,
    }
}

fn outcome(
    doc: &SpecDoc,
    scorecard: &Scorecard,
    written: Option<String>,
    verification: &str,
) -> String {
    let mut out = format!(
        "Current scorecard status: **{}** (commit `{}`).\n",
        scorecard.status, scorecard.commit
    );
    match written {
        Some(text) => {
            let label = match written_revision(verification) {
                Some(rev) => format!("Written verdict in verification.md (commit `{rev}`):"),
                None => "Written verdict in verification.md (revision not recorded):".to_owned(),
            };
            let _ = write!(out, "\n{label}\n\n{text}");
        }
        None => {
            let spec_outcome = doc.outcome();
            if !spec_outcome.is_empty() {
                let _ = write!(out, "\n{spec_outcome}");
            }
        }
    }
    out
}

fn evidence(doc: &SpecDoc, scorecard: &Scorecard, written: Option<String>) -> String {
    let results = scorecard.entry(verify::ACCEPTANCE_TESTS);
    let mut out = String::new();
    for scenario in &doc.scenarios {
        let tag = scenario.ac_tag().unwrap_or("untagged");
        let _ = writeln!(out, "**{tag}** {}", scenario.title);
        for step in scenario
            .steps
            .iter()
            .filter(|step| step.kind == crate::scenarios::StepKind::Then)
        {
            let _ = writeln!(out, "> {} {}", step.keyword.trim(), step.text);
        }
        let key = format!("{} {tag}", doc.dir.slug);
        let result = results.and_then(|entry| {
            entry
                .scenarios
                .iter()
                .find(|result| result.scenario == key)
                .map(|result| result.result.clone())
                .or_else(|| {
                    entry
                        .retired
                        .iter()
                        .find(|item| item.scenario == key)
                        .map(|item| format!("retired by {}", item.retired_by))
                })
        });
        let _ = writeln!(
            out,
            "\nAcceptance test: {}\n",
            result.unwrap_or_else(|| "no result".to_owned())
        );
    }
    if let Some(written) = written {
        out.push_str(&written);
        out.push('\n');
    }
    out
}

fn not_verified(scorecard: &Scorecard, written: Option<String>) -> String {
    let mut items: Vec<String> = scorecard
        .entries
        .iter()
        .filter(|entry| entry.status == Status::Skip)
        .map(|entry| format!("- {}: {}", entry.check, entry.metric))
        .collect();
    if let Some(written) = written.filter(|text| !is_none(text)) {
        items.push(written);
    }
    if items.is_empty() {
        "none".to_owned()
    } else {
        items.join("\n")
    }
}

fn where_to_read(repo: &Repo, base: &str, commit: &str, written: Option<String>) -> Result<String> {
    let rules = ReviewRules::load(&repo.tooling)?;
    let changed = git::diff_paths_between(&repo.root, base, commit)?;
    let mut lines = Vec::new();
    for rule in &rules.risk_rules {
        let globs = Globs::new(&rule.paths)?;
        for path in changed.iter().filter(|path| globs.matches(path)) {
            lines.push(format!("- `{path}`: {}", rule.reason));
        }
    }
    if let Some(written) = written {
        lines.push(written);
    }
    Ok(if lines.is_empty() {
        "No changed file matches a risk rule in quality/review-rules.yaml.".to_owned()
    } else {
        lines.join("\n")
    })
}

fn scorecard_table(scorecard: &Scorecard, written: Option<String>) -> String {
    let mut out =
        String::from("| Check | Status | Metric | Threshold | Route |\n|---|---|---|---|---|\n");
    for entry in &scorecard.entries {
        let _ = writeln!(
            out,
            "| `{}` | {} | {} | {} | {} |",
            entry.check,
            entry.status,
            entry.metric.replace('|', "\\|"),
            entry.threshold.replace('|', "\\|"),
            entry.route
        );
    }
    let _ = write!(
        out,
        "\nCommit `{}`, base `{}`, environment {}.\n",
        scorecard.commit, scorecard.base, scorecard.environment
    );
    if let Some(written) = written {
        let _ = write!(out, "\n{written}\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sections_come_from_the_numbered_list_after_review_packet() {
        let agents = "A human merges after reading the review packet.\n- **Human review:** the verifier writes the review packet in this order:\n 1. Outcome: what.\n 2. Evidence per scenario: x.\n 3. Try it: y.\n 4. Unrequested changes: z.\n 5. Changed expectations: a.\n 6. Not verified: b.\n 7. Where to read code: c.\n 8. Scorecard and provenance: d.\n\n Afterwards.\n";
        assert_eq!(
            sections(agents).unwrap(),
            [
                "Outcome",
                "Evidence per scenario",
                "Try it",
                "Unrequested changes",
                "Changed expectations",
                "Not verified",
                "Where to read code",
                "Scorecard and provenance"
            ]
        );
    }

    #[test]
    fn fewer_than_eight_sections_is_an_error() {
        assert!(sections("review packet:\n 1. Outcome: x\n 2. Try it: y\n").is_err());
    }

    #[test]
    fn none_is_recognised_in_its_usual_spellings() {
        for text in ["None.", "none", "  ", "NONE"] {
            assert!(is_none(text), "{text:?}");
        }
        assert!(!is_none("The mutation score, because no JSON was written."));
    }

    #[test]
    fn written_section_prefers_plain_heading_then_exact_ordinal_only() {
        let both = "## Unrequested changes\n\nPlain text.\n\n## 4. Unrequested changes\n\nNumbered text.\n";
        assert_eq!(
            written_section(both, 3, "Unrequested changes").as_deref(),
            Some("Plain text.")
        );

        let numbered = "## 4. Unrequested changes\n\nNumbered text.\n\n## 6. Not verified\n\nDocker skipped.\n";
        assert_eq!(
            written_section(numbered, 3, "Unrequested changes").as_deref(),
            Some("Numbered text.")
        );
        assert_eq!(
            written_section(numbered, 5, "Not verified").as_deref(),
            Some("Docker skipped.")
        );

        let wrong_ordinal =
            "## 5. Unrequested changes\n\nWrong slot.\n\n## 9. Not verified\n\nAlso wrong.\n";
        assert_eq!(
            written_section(wrong_ordinal, 3, "Unrequested changes"),
            None
        );
        assert_eq!(written_section(wrong_ordinal, 5, "Not verified"), None);
    }

    #[test]
    fn scorecard_table_preserves_verifier_written_provenance() {
        let scorecard = Scorecard {
            spec: Some("001-good".into()),
            state: Some("delivered".into()),
            tier: Some(1),
            commit: "a".repeat(40),
            base: "b".repeat(40),
            environment: "local".into(),
            status: Status::Pass,
            entries: vec![],
        };
        let rendered = scorecard_table(
            &scorecard,
            Some("Last implementer commit verified: `deadbeef1234`\nCI run: 999".into()),
        );
        assert!(rendered.contains("| Check | Status | Metric | Threshold | Route |"));
        assert!(rendered.contains("Commit `aaaa"));
        assert!(rendered.contains("Last implementer commit verified: `deadbeef1234`"));
        assert!(rendered.contains("CI run: 999"));
    }

    #[test]
    fn outcome_separates_current_scorecard_status_from_written_verdict() {
        let dir = SpecDir::parse("001-good").unwrap();
        let doc = SpecDoc::from_parts(
            dir,
            "# 001\n\n## Outcome\n\nSpec outcome.\n".into(),
            None,
            crate::scenarios::Parsed::default(),
        );
        let scorecard = Scorecard {
            spec: Some("001-good".into()),
            state: Some("delivered".into()),
            tier: Some(1),
            commit: "a".repeat(40),
            base: "b".repeat(40),
            environment: "local".into(),
            status: Status::Fail,
            entries: vec![],
        };
        let verification = "## Outcome\n\n**PASS** — all scenarios passed.\n\nLast implementer commit verified: `deadbeef1234`.\n";
        let rendered = outcome(
            &doc,
            &scorecard,
            written_section(verification, 0, "Outcome"),
            verification,
        );
        assert!(
            rendered.contains("Current scorecard status: **fail**"),
            "{rendered}"
        );
        assert!(rendered.contains(&"a".repeat(40)), "{rendered}");
        assert!(
            rendered.contains("Written verdict in verification.md (commit `deadbeef1234`)"),
            "{rendered}"
        );
        assert!(
            rendered.contains("**PASS** — all scenarios passed."),
            "{rendered}"
        );
    }

    #[test]
    fn outcome_does_not_attribute_verdict_to_malformed_or_ambiguous_revision() {
        let dir = SpecDir::parse("001-good").unwrap();
        let doc = SpecDoc::from_parts(
            dir,
            "# 001\n\n## Outcome\n\nSpec outcome.\n".into(),
            None,
            crate::scenarios::Parsed::default(),
        );
        let scorecard = Scorecard {
            spec: Some("001-good".into()),
            state: Some("delivered".into()),
            tier: Some(1),
            commit: "a".repeat(40),
            base: "b".repeat(40),
            environment: "local".into(),
            status: Status::Fail,
            entries: vec![],
        };
        for verification in [
            "## Outcome\n\n**PASS**.\n\nLast implementer commit verified: 0123456-dirty.\n",
            "## Outcome\n\n**PASS**.\n\nLast implementer commit verified: `1111111`\nLast implementer commit verified: `2222222`\n",
            "## Outcome\n\n**PASS**.\n\n<!-- Last implementer commit verified: `1111111` -->\n",
        ] {
            let rendered = outcome(
                &doc,
                &scorecard,
                written_section(verification, 0, "Outcome"),
                verification,
            );
            assert!(
                rendered.contains("Current scorecard status: **fail**"),
                "{rendered}"
            );
            assert!(
                rendered.contains("Written verdict in verification.md (revision not recorded):"),
                "{rendered}"
            );
            assert!(!rendered.contains("(commit `0123456`)"), "{rendered}");
            assert!(!rendered.contains("(commit `1111111`)"), "{rendered}");
            assert!(!rendered.contains("(commit `2222222`)"), "{rendered}");
        }
    }
}
