use std::ops::Range;

use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub title: String,
    pub line: usize,
    pub body: String,
    pub body_line: usize,
}

fn line_starts(text: &str) -> Vec<usize> {
    let mut starts = vec![0];
    for (index, byte) in text.bytes().enumerate() {
        if byte == b'\n' {
            starts.push(index + 1);
        }
    }
    starts
}

fn line_of(starts: &[usize], offset: usize) -> usize {
    starts.partition_point(|&start| start <= offset).max(1)
}

fn next_line_start(text: &str, offset: usize) -> usize {
    if offset == 0 {
        return 0;
    }
    if text.as_bytes().get(offset.saturating_sub(1)) == Some(&b'\n') {
        return offset.min(text.len());
    }
    match text[offset.min(text.len())..].find('\n') {
        Some(rel) => offset + rel + 1,
        None => text.len(),
    }
}

fn options() -> Options {
    Options::ENABLE_TABLES
}

pub fn sections(text: &str) -> Vec<Section> {
    let starts = line_starts(text);
    let mut headings: Vec<(String, Range<usize>)> = Vec::new();
    let mut container_depth = 0usize;
    let mut in_h2 = false;
    let mut h2_start = 0usize;
    let mut h2_title = String::new();

    for (event, range) in Parser::new_ext(text, options()).into_offset_iter() {
        match event {
            Event::Start(
                Tag::BlockQuote(_)
                | Tag::List(_)
                | Tag::Item
                | Tag::FootnoteDefinition(_)
                | Tag::HtmlBlock,
            ) => {
                container_depth += 1;
            }
            Event::End(
                TagEnd::BlockQuote(_)
                | TagEnd::List(_)
                | TagEnd::Item
                | TagEnd::FootnoteDefinition
                | TagEnd::HtmlBlock,
            ) => {
                container_depth = container_depth.saturating_sub(1);
            }
            Event::Start(Tag::Heading {
                level: HeadingLevel::H2,
                ..
            }) if container_depth == 0 => {
                in_h2 = true;
                h2_start = range.start;
                h2_title.clear();
            }
            Event::End(TagEnd::Heading(HeadingLevel::H2)) if in_h2 => {
                in_h2 = false;
                headings.push((h2_title.trim().to_owned(), h2_start..range.end));
            }
            Event::Text(chunk) | Event::Code(chunk) if in_h2 => {
                h2_title.push_str(&chunk);
            }
            Event::SoftBreak | Event::HardBreak if in_h2 => {
                h2_title.push(' ');
            }
            _ => {}
        }
    }

    let mut result = Vec::with_capacity(headings.len());
    for (index, (title, span)) in headings.iter().enumerate() {
        let line = line_of(&starts, span.start);
        let body_start = next_line_start(text, span.end);
        let body_end = headings
            .get(index + 1)
            .map_or(text.len(), |(_, next_span)| next_span.start);
        let body_line = line_of(&starts, body_start);
        let body = if body_start <= body_end {
            text[body_start..body_end].to_owned()
        } else {
            String::new()
        };
        result.push(Section {
            title: title.clone(),
            line,
            body,
            body_line,
        });
    }
    result
}

pub fn section(text: &str, title: &str) -> Option<Section> {
    sections(text)
        .into_iter()
        .find(|section| section.title.eq_ignore_ascii_case(title))
}

pub fn code_spans(text: &str) -> Vec<String> {
    let mut spans = Vec::new();
    for event in Parser::new_ext(text, options()) {
        if let Event::Code(code) = event {
            let trimmed = code.trim();
            if !trimmed.is_empty() {
                spans.push(trimmed.to_owned());
            }
        }
    }
    spans
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub first_line: usize,
    pub lines: Vec<String>,
}

pub fn fenced_blocks(text: &str, language: &str) -> Vec<Block> {
    let starts = line_starts(text);
    let mut blocks = Vec::new();
    let mut active: Option<(usize, String)> = None;

    for (event, range) in Parser::new_ext(text, options()).into_offset_iter() {
        match event {
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) => {
                let lang = info.split_whitespace().next().unwrap_or_default();
                if lang == language {
                    let opening_line = line_of(&starts, range.start);
                    active = Some((opening_line + 1, String::new()));
                }
            }
            Event::Text(chunk) => {
                if let Some((_, content)) = active.as_mut() {
                    content.push_str(&chunk);
                }
            }
            Event::End(TagEnd::CodeBlock) => {
                if let Some((first_line, content)) = active.take() {
                    let lines = content.lines().map(str::to_owned).collect();
                    blocks.push(Block { first_line, lines });
                }
            }
            _ => {}
        }
    }
    blocks
}

pub fn non_code_lines(text: &str) -> Vec<&str> {
    let mut code_ranges: Vec<Range<usize>> = Vec::new();
    let mut code_start: Option<usize> = None;
    for (event, range) in Parser::new_ext(text, options()).into_offset_iter() {
        match event {
            Event::Start(Tag::CodeBlock(_)) => {
                code_start = Some(range.start);
            }
            Event::End(TagEnd::CodeBlock) => {
                if let Some(start) = code_start.take() {
                    code_ranges.push(start..range.end);
                }
            }
            _ => {}
        }
    }
    let mut lines = Vec::new();
    let mut offset = 0usize;
    for line in text.split_inclusive('\n') {
        let end = offset + line.len();
        let trimmed = line.strip_suffix('\n').unwrap_or(line);
        let trimmed = trimmed.strip_suffix('\r').unwrap_or(trimmed);
        let in_code = code_ranges
            .iter()
            .any(|range| offset < range.end && end > range.start);
        if !in_code {
            lines.push(trimmed);
        }
        offset = end;
    }
    lines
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
    fn sections_and_fences_follow_commonmark_rules() {
        let doc = "# Title\n\n## Outcome\n\n~~~gherkin\n## not a heading\nScenario: tilde\n~~~\n\n    ## indented code heading\n\n> ## quoted heading\n\n````gherkin\n```\nScenario: four-tick\n````\n\n## Risk tier\n\nTier 1.\n";
        let titles: Vec<_> = sections(doc).into_iter().map(|s| s.title).collect();
        assert_eq!(titles, ["Outcome", "Risk tier"]);
        let blocks = fenced_blocks(doc, "gherkin");
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0].first_line, 6);
        assert_eq!(blocks[0].lines, ["## not a heading", "Scenario: tilde"]);
        assert_eq!(blocks[1].lines, ["```", "Scenario: four-tick"]);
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
    fn code_spans_are_listed_in_order_and_ignore_fenced_blocks() {
        assert_eq!(
            code_spans(
                "| CLI | `aperture dev spec`, ``a `b` c``, `role` |\n\n```sh\n`ignored`\n```\n"
            ),
            ["aperture dev spec", "a `b` c", "role"]
        );
    }

    #[test]
    fn non_code_lines_exclude_fenced_and_indented_code_blocks() {
        let doc = "Verdict: pass.\n\n~~~text\nLast implementer commit verified: deadbee\n~~~\n\n    Last implementer commit verified: badc0de\n\nLast implementer commit verified: `1234567`.\n";
        let lines = non_code_lines(doc);
        assert!(!lines.iter().any(|l| l.contains("deadbee")));
        assert!(!lines.iter().any(|l| l.contains("badc0de")));
        assert!(lines.iter().any(|l| l.contains("1234567")));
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
