use std::sync::LazyLock;

use regex::Regex;

use crate::error::{Error, Result};
use crate::repo::{Repo, SpecDir};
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
    if !SLUG.is_match(slug) {
        return Err(Error::new(format!(
            "{slug:?} is not a slug: use lowercase words joined by hyphens, like brand-catalog"
        )));
    }
    let specs = repo.specs()?;
    if let Some(existing) = specs.iter().find(|spec| spec.slug == slug) {
        return Err(Error::new(format!(
            "specs/{} already exists",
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
    let layout = ReviewRules::load(&repo.tooling)?.spec_layout;
    let title = title(&dir);
    crate::error::write(
        &repo.path(&dir.spec()),
        &spec_template(&title, &layout.spec_headings),
    )?;
    crate::error::write(
        &repo.path(&dir.plan()),
        &plan_template(&title, &layout.plan_headings),
    )?;
    Ok(dir)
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
}
