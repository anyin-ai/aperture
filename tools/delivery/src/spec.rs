use std::sync::LazyLock;

use regex::Regex;

use crate::error::Result;
use crate::markdown;
use crate::repo::{Repo, SpecDir};
use crate::scenarios::{self, Scenario};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Supersede {
    pub spec: String,
    pub tag: String,
    pub replaced_by: Option<String>,
    pub line: usize,
}

impl Supersede {
    pub fn key(&self) -> String {
        format!("{} {}", self.spec, self.tag)
    }
}

#[derive(Debug, Clone)]
pub struct SpecDoc {
    pub dir: SpecDir,
    pub text: String,
    pub headings: Vec<String>,
    pub tier: Option<u8>,
    pub supersedes: Vec<Supersede>,
    pub scenarios: Vec<Scenario>,
    pub parse_errors: Vec<(usize, String)>,
    pub plan: Option<String>,
}

static TIER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^Tier\s+([12])(?:\.(?:\s|$)|[:;,—–\-]|\s|$)").unwrap());
static SUPERSEDE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^`?(?P<spec>[A-Za-z0-9][\w-]*)\s+(?P<tag>@AC-\d+)`?(?:[^\w-]|$)").unwrap()
});
static REPLACED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\breplaced by\s+`?(@AC-\d+)`?(?:[^\w-]|$)").unwrap());

impl SpecDoc {
    pub fn load(repo: &Repo, dir: &SpecDir) -> Result<Self> {
        let text = crate::error::read(&repo.path(&dir.spec()))?;
        let plan_path = repo.path(&dir.plan());
        let plan = plan_path
            .is_file()
            .then(|| crate::error::read(&plan_path))
            .transpose()?;
        let parsed = scenarios::parse(&repo.tooling, &dir.name, &text)?;
        Ok(Self::from_parts(dir.clone(), text, plan, parsed))
    }

    pub fn from_parts(
        dir: SpecDir,
        text: String,
        plan: Option<String>,
        parsed: scenarios::Parsed,
    ) -> Self {
        let sections = markdown::sections(&text);
        let headings = sections
            .iter()
            .map(|section| section.title.clone())
            .collect();
        let tier = sections
            .iter()
            .find(|section| section.title.eq_ignore_ascii_case("Risk tier"))
            .and_then(|section| parse_tier(&section.body));
        let supersedes = sections
            .iter()
            .find(|section| section.title.eq_ignore_ascii_case("Supersedes"))
            .map(|section| parse_supersedes(&section.body, section.body_line))
            .unwrap_or_default();
        Self {
            dir,
            text,
            headings,
            tier,
            supersedes,
            scenarios: parsed.scenarios,
            parse_errors: parsed.errors,
            plan,
        }
    }

    pub fn path(&self) -> String {
        self.dir.spec()
    }

    pub fn location(&self, line: usize) -> String {
        format!("{}:{line}", self.dir.spec())
    }

    pub fn scenario(&self, tag: &str) -> Option<&Scenario> {
        self.scenarios
            .iter()
            .find(|scenario| scenario.ac_tags().contains(&tag))
    }

    pub fn what_enters(&self) -> Vec<String> {
        self.plan
            .as_deref()
            .and_then(|plan| markdown::section(plan, "What enters"))
            .map(|section| markdown::code_spans(&section.body))
            .unwrap_or_default()
    }

    pub fn outcome(&self) -> String {
        markdown::section(&self.text, "Outcome")
            .map(|section| section.body.trim().to_owned())
            .unwrap_or_default()
    }
}

pub fn parse_tier(body: &str) -> Option<u8> {
    let first = markdown::non_code_lines(body)
        .into_iter()
        .map(str::trim)
        .find(|line| !line.is_empty())?;
    TIER.captures(first)?.get(1)?.as_str().parse().ok()
}

pub fn supersedes_in(text: &str) -> Vec<Supersede> {
    markdown::section(text, "Supersedes")
        .map(|section| parse_supersedes(&section.body, section.body_line))
        .unwrap_or_default()
}

pub fn parse_supersedes(body: &str, first_line: usize) -> Vec<Supersede> {
    markdown::list_items(body, first_line)
        .into_iter()
        .filter_map(|item| {
            let captures = SUPERSEDE.captures(item.text.trim())?;
            Some(Supersede {
                spec: captures["spec"].to_owned(),
                tag: captures["tag"].to_owned(),
                replaced_by: REPLACED.captures(&item.text).map(|c| c[1].to_owned()),
                line: item.line,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supersedes_entries_name_a_spec_a_tag_and_a_replacement() {
        let body = "\n- `000 @AC-2`. The root page changed. Replaced by `@AC-10`.\n- good @AC-1, replaced by @AC-1.\n";
        let entries = parse_supersedes(body, 30);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].key(), "000 @AC-2");
        assert_eq!(entries[0].replaced_by.as_deref(), Some("@AC-10"));
        assert_eq!(entries[0].line, 31);
        assert_eq!(entries[1].key(), "good @AC-1");
        assert_eq!(entries[1].replaced_by.as_deref(), Some("@AC-1"));
    }

    #[test]
    fn none_supersedes_nothing() {
        assert!(parse_supersedes("\nNone. The scenarios of spec 002 still hold.\n", 1).is_empty());
    }

    #[test]
    fn the_tier_and_what_enters_are_read() {
        let dir = SpecDir::parse("007-red").unwrap();
        let doc = SpecDoc::from_parts(
            dir,
            "# 007\n\n## Risk tier\n\nTier 2. Sign-in.\n".into(),
            Some(
                "## What enters\n\n| CLI | `frob launch` |\n\n## Order of work\n\n`not this`\n"
                    .into(),
            ),
            scenarios::Parsed::default(),
        );
        assert_eq!(doc.tier, Some(2));
        assert_eq!(doc.what_enters(), ["frob launch"]);
    }

    #[test]
    fn unsupported_risk_tiers_are_rejected_and_explanations_preserved() {
        let tier_of = |body: &str| {
            let dir = SpecDir::parse("007-red").unwrap();
            SpecDoc::from_parts(
                dir,
                format!("# 007\n\n## Risk tier\n\n{body}\n"),
                None,
                scenarios::Parsed::default(),
            )
            .tier
        };
        assert_eq!(tier_of("Tier 1."), Some(1));
        assert_eq!(tier_of("Tier 2. Sign-in."), Some(2));
        assert_eq!(tier_of("Tier 10."), None);
        assert_eq!(tier_of("Tier 20. Extra."), None);
        assert_eq!(tier_of("Tier 3."), None);
        assert_eq!(tier_of("Tier 0."), None);
        assert_eq!(tier_of("Tier 1.5."), None);
    }

    #[test]
    fn supersedes_ignores_code_examples_and_html_comments() {
        let body = concat!(
            "\nExample:\n\n```markdown\n",
            "- example @AC-1. Replaced by @AC-2.\n",
            "```\n\n",
            "    - indented @AC-3. Replaced by @AC-4.\n\n",
            "<!--\n- commented @AC-5. Replaced by @AC-6.\n-->\n\n",
            "- `good @AC-1`. Replaced by `@AC-2`.\n",
        );
        let entries = parse_supersedes(body, 20);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].key(), "good @AC-1");
        assert_eq!(entries[0].replaced_by.as_deref(), Some("@AC-2"));
    }

    #[test]
    fn supersedes_rejects_malformed_unicode_tag_suffixes() {
        let body = concat!(
            "\n- 001-a @AC-2é. Replaced by @AC-3.\n",
            "- `001-a @AC-2é`. Replaced by `@AC-3`.\n",
            "- 001-a @AC-4. Replaced by @AC-5é.\n",
            "- `001-a @AC-6`. Replaced by `@AC-7`.\n",
        );
        let entries = parse_supersedes(body, 1);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].key(), "001-a @AC-4");
        assert_eq!(entries[0].replaced_by, None);
        assert_eq!(entries[1].key(), "001-a @AC-6");
        assert_eq!(entries[1].replaced_by.as_deref(), Some("@AC-7"));
    }
}
