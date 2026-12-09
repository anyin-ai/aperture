#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub title: String,
    pub line: usize,
    pub body: String,
    pub body_line: usize,
}

pub fn sections(text: &str) -> Vec<Section> {
    let mut sections: Vec<Section> = Vec::new();
    let mut fenced = false;
    for (index, line) in text.lines().enumerate() {
        if line.starts_with("```") {
            fenced = !fenced;
        }
        if !fenced && let Some(title) = line.strip_prefix("## ") {
            sections.push(Section {
                title: title.trim().to_owned(),
                line: index + 1,
                body: String::new(),
                body_line: index + 2,
            });
            continue;
        }
        if let Some(current) = sections.last_mut() {
            current.body.push_str(line);
            current.body.push('\n');
        }
    }
    sections
}

pub fn section(text: &str, title: &str) -> Option<Section> {
    sections(text)
        .into_iter()
        .find(|section| section.title.eq_ignore_ascii_case(title))
}

pub fn code_spans(text: &str) -> Vec<String> {
    let mut spans = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('`') {
        let after = &rest[start + 1..];
        let Some(end) = after.find('`') else { break };
        let span = after[..end].trim();
        if !span.is_empty() {
            spans.push(span.to_owned());
        }
        rest = &after[end + 1..];
    }
    spans
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub first_line: usize,
    pub lines: Vec<String>,
}

pub fn fenced_blocks(text: &str, language: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut current: Option<Block> = None;
    let mut other = false;
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim_start();
        if let Some(info) = trimmed.strip_prefix("```") {
            if let Some(block) = current.take() {
                blocks.push(block);
            } else if other {
                other = false;
            } else if info.trim() == language {
                current = Some(Block {
                    first_line: index + 2,
                    lines: Vec::new(),
                });
            } else {
                other = true;
            }
            continue;
        }
        if let Some(block) = current.as_mut() {
            block.lines.push(line.to_owned());
        }
    }
    blocks
}

pub fn without_quotes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut open: Option<char> = None;
    for character in text.chars() {
        match open {
            Some(quote) if character == quote => {
                open = None;
                out.push(' ');
            }
            Some(_) => {}
            None if matches!(character, '"' | '`' | '“') => {
                open = Some(if character == '“' { '”' } else { character });
            }
            None => out.push(character),
        }
    }
    out
}

pub fn contains_phrase(haystack: &str, phrase: &str) -> bool {
    contains_exact(&haystack.to_lowercase(), &phrase.to_lowercase())
}

pub fn contains_exact(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    let is_word = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
    let mut start = 0;
    while let Some(found) = haystack[start..].find(needle) {
        let begin = start + found;
        let end = begin + needle.len();
        let before = haystack[..begin].chars().next_back();
        let after = haystack[end..].chars().next();
        let boundary_before = before.is_none_or(|c| !is_word(c) || !needle.starts_with(is_word));
        let boundary_after = after.is_none_or(|c| !is_word(c) || !needle.ends_with(is_word));
        if boundary_before && boundary_after {
            return true;
        }
        start = begin + needle.chars().next().map_or(1, char::len_utf8);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC: &str = "# Title\n\n## Outcome\n\nText.\n\n```gherkin\n## not a heading\nScenario: x\n```\n\n## Risk tier\n\nTier 2.\n";

    #[test]
    fn sections_skip_headings_inside_fences() {
        let titles: Vec<_> = sections(DOC).into_iter().map(|s| s.title).collect();
        assert_eq!(titles, ["Outcome", "Risk tier"]);
    }

    #[test]
    fn a_section_body_starts_after_its_heading() {
        let risk = section(DOC, "risk tier").unwrap();
        assert_eq!(risk.line, 12);
        assert_eq!(risk.body.trim(), "Tier 2.");
    }

    #[test]
    fn gherkin_blocks_keep_their_line_numbers() {
        let blocks = fenced_blocks(DOC, "gherkin");
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].first_line, 8);
        assert_eq!(blocks[0].lines, ["## not a heading", "Scenario: x"]);
    }

    #[test]
    fn other_fences_are_not_gherkin() {
        let text = "```text\nScenario: no\n```\n```gherkin\nScenario: yes\n```\n";
        let blocks = fenced_blocks(text, "gherkin");
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].lines, ["Scenario: yes"]);
    }

    #[test]
    fn code_spans_are_listed_in_order() {
        assert_eq!(
            code_spans("| CLI | `aperture dev spec`, `role` |"),
            ["aperture dev spec", "role"]
        );
    }

    #[test]
    fn quoted_text_is_removed() {
        assert_eq!(
            without_quotes(r#"says "tenant" for a `tenant`"#)
                .split_whitespace()
                .collect::<Vec<_>>(),
            ["says", "for", "a"]
        );
    }

    #[test]
    fn phrases_match_whole_words_without_case() {
        assert!(contains_phrase("Given a Tenant exists", "tenant"));
        assert!(!contains_phrase("Given the tenants exist", "tenant"));
        assert!(!contains_phrase("maintenant", "tenant"));
        assert!(contains_phrase("an LLM call is made", "LLM call"));
    }

    #[test]
    fn exact_matches_respect_case_and_words() {
        assert!(contains_exact(r#"runs "aperture dev role check""#, "role"));
        assert!(!contains_exact("a commit with Role: implementer", "role"));
        assert!(!contains_exact("the controller", "role"));
        assert!(contains_exact("in tests/acceptance/x", "tests/acceptance/"));
    }
}
