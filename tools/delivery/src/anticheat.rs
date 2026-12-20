use std::collections::{BTreeMap, BTreeSet};

use regex::Regex;
use serde::Serialize;

use crate::check::Disputes;
use crate::error::{Error, Result};
use crate::git::{self, DiffLine};
use crate::lock::{self, Lock};
use crate::repo::{Repo, SpecDir};
use crate::rules::{AntiCheat, Globs, LineKind, ReviewRules, Scope};

pub const ANTI_CHEAT: &str = "anti-cheat";
pub const SELF_COMPARISON: &str = "self-comparison";
const SUPPRESSION_WITHOUT_REASON: &str = "suppression-without-reason";
const ESLINT_DISABLE: &str = concat!("eslint-", "disable");
const SELF_COMPARISON_MESSAGE: &str = "an assertion that compares a value with itself cannot fail and asserts nothing; assert on what the scenario's Then names (AGENTS.md, Behavior by Example)";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Hit {
    pub path: String,
    pub line: usize,
    pub rule: String,
    pub message: String,
    pub removed: bool,
}

impl Hit {
    pub fn evidence(&self) -> String {
        let side = if self.removed { " (removed line)" } else { "" };
        format!(
            "{}:{}{side}: {} [{}]",
            self.path, self.line, self.message, self.rule
        )
    }
}

struct Compiled<'a> {
    rule: &'a crate::rules::AntiCheatRule,
    pattern: Regex,
    unless: Option<Regex>,
}

impl Compiled<'_> {
    fn matches(&self, path: &str, text: &str, rust_unreasoned: Option<bool>) -> bool {
        let pattern_hit = match &self.unless {
            None => self.pattern.is_match(text),
            Some(unless) => {
                let mut skip_until = 0usize;
                let mut hit = false;
                for found in self.pattern.find_iter(text) {
                    if found.start() < skip_until {
                        continue;
                    }
                    let Some(exempt) = unless
                        .find_at(text, found.start())
                        .filter(|exempt| exempt.start() == found.start())
                    else {
                        hit = true;
                        break;
                    };
                    skip_until = exempt_span_end(text, found.start(), exempt.end());
                }
                hit
            }
        };
        pattern_hit
            || (self.rule.id == SUPPRESSION_WITHOUT_REASON
                && path_extension(path) == "rs"
                && match rust_unreasoned {
                    Some(unreasoned) => unreasoned,
                    None => unreasoned_cfg_attr_allow(text),
                })
    }
}

fn exempt_span_end(text: &str, start: usize, exempt_end: usize) -> usize {
    if text[start..].starts_with(ESLINT_DISABLE) {
        let before = text[..start].trim_end();
        if before.ends_with("//") {
            return text.len();
        }
        if before.ends_with("/*") {
            return text[start..]
                .find("*/")
                .map(|pos| start + pos + 2)
                .unwrap_or(text.len());
        }
    }
    exempt_end
}

fn path_extension(path: &str) -> &str {
    path.rsplit_once('.')
        .map(|(_, ext)| ext)
        .unwrap_or_default()
}

fn has_regex_literals(path: &str) -> bool {
    matches!(
        path_extension(path),
        "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs"
    )
}

fn unreasoned_cfg_attr_allow(text: &str) -> bool {
    !unreasoned_cfg_attr_allow_lines(&mask_rust_source(text)).is_empty()
}

fn unreasoned_cfg_attr_allow_lines(masked_source: &str) -> BTreeSet<usize> {
    let mut lines = BTreeSet::new();
    let bytes = masked_source.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'#' {
            i += 1;
            continue;
        }
        let rest = &masked_source[i + 1..];
        let after_bang = rest.strip_prefix('!').unwrap_or(rest);
        let Some(after_bracket) = after_bang.strip_prefix('[') else {
            i += 1;
            continue;
        };
        let after_ws = after_bracket.trim_start();
        let Some(after_attr) = after_ws.strip_prefix("cfg_attr") else {
            i += 1;
            continue;
        };
        let after_attr_ws = after_attr.trim_start();
        if !after_attr_ws.starts_with('(') {
            i += 1;
            continue;
        }
        let inner_offset = masked_source.len() - after_attr_ws.len() + 1;
        let (inner, tail) = match balanced(after_attr_ws) {
            Some((inner, tail)) => (inner, tail),
            None => (after_attr_ws[1..].to_owned(), ""),
        };
        let mut scan_offset = 0usize;
        while let Some(rel_paren) = find_call(&inner[scan_offset..], "allow") {
            let allow_paren_rel = scan_offset + rel_paren;
            let allow_kw_start = inner[scan_offset..allow_paren_rel]
                .rfind("allow")
                .map(|pos| inner_offset + scan_offset + pos)
                .unwrap_or(inner_offset + allow_paren_rel);
            match balanced(&inner[allow_paren_rel..]) {
                Some((args, next)) => {
                    let span_end = inner_offset + inner.len() - next.len();
                    if !has_rust_reason(&args) {
                        record_line_span(masked_source, allow_kw_start, span_end, &mut lines);
                    }
                    scan_offset = inner.len() - next.len();
                }
                None => {
                    let span_end = inner_offset + inner.len();
                    if !has_rust_reason(&inner[allow_paren_rel + 1..]) {
                        record_line_span(masked_source, allow_kw_start, span_end, &mut lines);
                    }
                    break;
                }
            }
        }
        i = masked_source.len() - tail.len();
    }
    lines
}

fn record_line_span(source: &str, start: usize, end: usize, lines: &mut BTreeSet<usize>) {
    let first = source[..start].bytes().filter(|&b| b == b'\n').count() + 1;
    let extra = source[start..end]
        .trim_end_matches(['\n', '\r'])
        .bytes()
        .filter(|&b| b == b'\n')
        .count();
    for line_no in first..=first + extra {
        lines.insert(line_no);
    }
}

fn mask_rust_source(source: &str) -> String {
    let bytes = source.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    let push_masked = |out: &mut Vec<u8>, byte: u8| {
        if byte == b'\n' || byte == b'\r' {
            out.push(byte);
        } else {
            out.push(b' ');
        }
    };
    while i < bytes.len() {
        if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'/') {
            while i < bytes.len() && bytes[i] != b'\n' {
                push_masked(&mut out, bytes[i]);
                i += 1;
            }
            continue;
        }
        if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'*') {
            let mut depth = 1usize;
            push_masked(&mut out, bytes[i]);
            push_masked(&mut out, bytes[i + 1]);
            i += 2;
            while i < bytes.len() && depth > 0 {
                if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'*') {
                    depth += 1;
                    push_masked(&mut out, bytes[i]);
                    push_masked(&mut out, bytes[i + 1]);
                    i += 2;
                } else if bytes[i] == b'*' && bytes.get(i + 1) == Some(&b'/') {
                    depth -= 1;
                    push_masked(&mut out, bytes[i]);
                    push_masked(&mut out, bytes[i + 1]);
                    i += 2;
                } else {
                    push_masked(&mut out, bytes[i]);
                    i += 1;
                }
            }
            continue;
        }
        if let Some(end) = skip_rust_raw_string(bytes, i) {
            for &byte in &bytes[i..end] {
                push_masked(&mut out, byte);
            }
            i = end;
            continue;
        }
        let is_prefixed_string = (bytes[i] == b'b' || bytes[i] == b'c')
            && bytes.get(i + 1) == Some(&b'"')
            && !(i > 0 && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_'));
        if bytes[i] == b'"' || is_prefixed_string {
            if is_prefixed_string {
                push_masked(&mut out, bytes[i]);
                i += 1;
            }
            push_masked(&mut out, bytes[i]);
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    push_masked(&mut out, bytes[i]);
                    i += 1;
                    if i < bytes.len() {
                        push_masked(&mut out, bytes[i]);
                        i += 1;
                    }
                } else if bytes[i] == b'"' {
                    push_masked(&mut out, bytes[i]);
                    i += 1;
                    break;
                } else {
                    push_masked(&mut out, bytes[i]);
                    i += 1;
                }
            }
            continue;
        }
        if let Some(end) = skip_rust_char_literal(source, i) {
            for &byte in &bytes[i..end] {
                push_masked(&mut out, byte);
            }
            i = end;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).expect("masked Rust source preserves UTF-8")
}

fn skip_rust_char_literal(source: &str, start: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let quote_pos = match bytes[start] {
        b'\'' => start,
        b'b' if bytes.get(start + 1) == Some(&b'\'')
            && !(start > 0
                && (bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_')) =>
        {
            start + 1
        }
        _ => return None,
    };
    let rest = &source[quote_pos + 1..];
    if let Some(after_slash) = rest.strip_prefix('\\') {
        let escaped = after_slash.chars().next()?;
        if escaped == '\n' || escaped == '\r' {
            return None;
        }
        let mut pos = quote_pos + 2 + escaped.len_utf8();
        while pos < bytes.len() && bytes[pos] != b'\n' && bytes[pos] != b'\r' {
            if bytes[pos] == b'\'' {
                return Some(pos + 1);
            }
            pos += 1;
        }
        return None;
    }
    let ch = rest.chars().next()?;
    if ch != '\'' && ch != '\n' && ch != '\r' && rest[ch.len_utf8()..].starts_with('\'') {
        return Some(quote_pos + 1 + ch.len_utf8() + 1);
    }
    None
}

fn skip_rust_raw_string(bytes: &[u8], start: usize) -> Option<usize> {
    let r_pos = match bytes[start] {
        b'r' => start,
        b'b' | b'c' if bytes.get(start + 1) == Some(&b'r') => start + 1,
        _ => return None,
    };
    if start > 0 && (bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_') {
        return None;
    }
    let mut pos = r_pos + 1;
    let mut hashes = 0usize;
    while pos < bytes.len() && bytes[pos] == b'#' {
        hashes += 1;
        pos += 1;
    }
    if bytes.get(pos) != Some(&b'"') {
        return None;
    }
    pos += 1;
    while pos < bytes.len() {
        if bytes[pos] == b'"' {
            pos += 1;
            let mut closing = 0usize;
            while closing < hashes && pos + closing < bytes.len() && bytes[pos + closing] == b'#' {
                closing += 1;
            }
            if closing == hashes {
                return Some(pos + closing);
            }
        } else {
            pos += 1;
        }
    }
    Some(bytes.len())
}

fn has_rust_reason(args: &str) -> bool {
    let mut offset = 0;
    while let Some(found) = args[offset..].find("reason") {
        let at = offset + found;
        let before = args[..at].chars().next_back();
        let after = args[at + "reason".len()..].trim_start();
        if !before.is_some_and(|c| c.is_alphanumeric() || c == '_') && after.starts_with('=') {
            return true;
        }
        offset = at + "reason".len();
    }
    false
}

pub fn run(repo: &Repo, base: &str) -> Result<Vec<Hit>> {
    let rules = ReviewRules::load(&repo.tooling)?;
    let head = git::resolve(&repo.root, "HEAD")?;
    let lines = git::diff_lines_between(&repo.root, base, &head)?;
    let repaired = approved_repairs(repo, base, &lines)?;
    let rust_masked = masked_rust_head_lines(repo, &head, &lines)?;
    scan_with_context(&rules.anti_cheat, &lines, &repaired, &rust_masked)
}

fn masked_rust_head_lines(
    repo: &Repo,
    head: &str,
    lines: &[DiffLine],
) -> Result<BTreeMap<String, BTreeSet<usize>>> {
    let mut paths: BTreeSet<&str> = BTreeSet::new();
    for line in lines {
        if line.added && path_extension(&line.path) == "rs" {
            paths.insert(line.path.as_str());
        }
    }
    let mut masked = BTreeMap::new();
    for path in paths {
        let source = git::show_file(&repo.root, head, path)?.ok_or_else(|| {
            Error::new(format!(
                "cannot read committed Rust source {path} at {head}"
            ))
        })?;
        masked.insert(
            path.to_owned(),
            unreasoned_cfg_attr_allow_lines(&mask_rust_source(&source)),
        );
    }
    Ok(masked)
}

pub fn scan(config: &AntiCheat, lines: &[DiffLine]) -> Result<Vec<Hit>> {
    scan_with_repairs(config, lines, &BTreeSet::new())
}

fn scan_with_repairs(
    config: &AntiCheat,
    lines: &[DiffLine],
    approved_repairs: &BTreeSet<String>,
) -> Result<Vec<Hit>> {
    scan_with_context(config, lines, approved_repairs, &BTreeMap::new())
}

fn scan_with_context(
    config: &AntiCheat,
    lines: &[DiffLine],
    approved_repairs: &BTreeSet<String>,
    rust_unreasoned: &BTreeMap<String, BTreeSet<usize>>,
) -> Result<Vec<Hit>> {
    let tests = Globs::new(&config.test_paths)?;
    let ignored = Globs::new(&config.ignore_paths)?;
    let compile = |pattern: &str| {
        Regex::new(pattern)
            .map_err(|error| Error::new(format!("bad anti-cheat pattern {pattern:?}: {error}")))
    };
    let rules: Vec<Compiled> = config
        .rules
        .iter()
        .map(|rule| {
            Ok(Compiled {
                rule,
                pattern: compile(&rule.pattern)?,
                unless: rule.unless.as_deref().map(compile).transpose()?,
            })
        })
        .collect::<Result<_>>()?;
    let relevant: Vec<&DiffLine> = lines
        .iter()
        .filter(|line| {
            let extension = path_extension(&line.path);
            config.code_extensions.iter().any(|ext| ext == extension)
                && !ignored.matches(&line.path)
        })
        .collect();
    let rust_unreasoned_line = |line: &DiffLine| -> Option<bool> {
        if !line.added || path_extension(&line.path) != "rs" {
            return None;
        }
        rust_unreasoned
            .get(&line.path)
            .map(|unreasoned| unreasoned.contains(&line.line))
    };
    let is_test = |line: &DiffLine| tests.matches(&line.path);
    let flagged = |line: &DiffLine| {
        rules.iter().any(|other| {
            other.rule.lines == LineKind::Added
                && other.rule.applies_to != Scope::Product
                && other.matches(&line.path, &line.text, rust_unreasoned_line(line))
        })
    };
    let vacuous = |line: &DiffLine| {
        is_test(line) && (self_comparison_in(&line.path, &line.text) || flagged(line))
    };
    let mut hits: Vec<Hit> = relevant
        .iter()
        .filter(|line| {
            line.added
                && is_test(line)
                && self_comparison_in(&line.path, &line.text)
                && !flagged(line)
        })
        .map(|line| Hit {
            path: line.path.clone(),
            line: line.line,
            rule: SELF_COMPARISON.to_owned(),
            message: SELF_COMPARISON_MESSAGE.to_owned(),
            removed: false,
        })
        .collect();
    for compiled in &rules {
        let rule = compiled.rule;
        let in_scope = |line: &DiffLine| match rule.applies_to {
            Scope::Any => true,
            Scope::Test => tests.matches(&line.path),
            Scope::Product => !tests.matches(&line.path),
        };
        let matches =
            |line: &DiffLine| compiled.matches(&line.path, &line.text, rust_unreasoned_line(line));
        match rule.lines {
            LineKind::Added => {
                for line in relevant
                    .iter()
                    .filter(|line| line.added && in_scope(line) && matches(line))
                {
                    hits.push(Hit {
                        path: line.path.clone(),
                        line: line.line,
                        rule: rule.id.clone(),
                        message: rule.message.clone(),
                        removed: false,
                    });
                }
            }
            LineKind::Removed => {
                let mut added_moves: BTreeMap<(&str, &str), usize> = BTreeMap::new();
                for line in relevant
                    .iter()
                    .filter(|line| line.added && in_scope(line) && matches(line) && !vacuous(line))
                {
                    *added_moves
                        .entry((line.path.as_str(), line.text.trim()))
                        .or_default() += 1;
                }
                let mut unmatched_removed = Vec::new();
                for line in relevant
                    .iter()
                    .filter(|line| !line.added && in_scope(line) && matches(line))
                {
                    if let Some(remaining) =
                        added_moves.get_mut(&(line.path.as_str(), line.text.trim()))
                        && *remaining > 0
                    {
                        *remaining -= 1;
                        continue;
                    }
                    unmatched_removed.push(*line);
                }
                let mut repair_replacements: BTreeMap<&str, usize> = BTreeMap::new();
                for ((path, _), remaining) in added_moves {
                    if remaining > 0 && approved_repairs.contains(path) {
                        *repair_replacements.entry(path).or_default() += remaining;
                    }
                }
                for line in unmatched_removed {
                    if let Some(remaining) = repair_replacements.get_mut(line.path.as_str())
                        && *remaining > 0
                    {
                        *remaining -= 1;
                        continue;
                    }
                    hits.push(Hit {
                        path: line.path.clone(),
                        line: line.line,
                        rule: rule.id.clone(),
                        message: rule.message.clone(),
                        removed: true,
                    });
                }
            }
        }
    }
    hits.sort_by(|a, b| {
        (&a.path, a.line, a.removed, &a.rule).cmp(&(&b.path, b.line, b.removed, &b.rule))
    });
    Ok(hits)
}

fn approved_repairs(repo: &Repo, base: &str, lines: &[DiffLine]) -> Result<BTreeSet<String>> {
    let mut by_spec: BTreeMap<SpecDir, BTreeSet<&str>> = BTreeMap::new();
    for line in lines.iter().filter(|line| !line.added) {
        let Some(rest) = line.path.strip_prefix("tests/acceptance/") else {
            continue;
        };
        let Some((folder, _)) = rest.split_once('/') else {
            continue;
        };
        let Some(spec) = SpecDir::parse(folder) else {
            continue;
        };
        by_spec.entry(spec).or_default().insert(line.path.as_str());
    }
    if by_spec.is_empty() {
        return Ok(BTreeSet::new());
    }
    let dirty: BTreeSet<String> = git::dirty_paths(&repo.root)?.into_iter().collect();
    let mut approved = BTreeSet::new();
    for (spec, paths) in by_spec {
        if dirty.contains(&spec.disputes()) || dirty.contains(&spec.lock()) {
            continue;
        }
        let Some(base_disputes_text) = git::show_file(&repo.root, base, &spec.disputes())? else {
            continue;
        };
        let base_disputes = Disputes::parse(&base_disputes_text);
        let head_disputes = Disputes::load(repo, &spec)?;
        let Some(lock) = Lock::load(repo, &spec)? else {
            continue;
        };
        if lock.spec != spec.name {
            continue;
        }
        for path in paths {
            if dirty.contains(path)
                || !base_disputes.accepted(path)
                || !head_disputes.accepted(path)
            {
                continue;
            }
            let Some(locked) = lock.tests.iter().find(|entry| entry.file == path) else {
                continue;
            };
            let disk_path = repo.path(path);
            if !disk_path.is_file() || lock::sha256(&disk_path)? != locked.sha256 {
                continue;
            }
            approved.insert(path.to_owned());
        }
    }
    Ok(approved)
}

pub fn self_comparison(text: &str) -> bool {
    self_comparison_with_regex(text, true)
}

fn self_comparison_in(path: &str, text: &str) -> bool {
    self_comparison_with_regex(text, has_regex_literals(path))
}

fn self_comparison_with_regex(text: &str, regex_literals: bool) -> bool {
    expect_self_comparison(text, regex_literals)
        || ["assert_eq!", "assertEquals", "assertSame"]
            .iter()
            .any(|call| call_args(text, call).is_some_and(|args| same_pair(&args, regex_literals)))
        || ["assert!", "assertTrue", "assert"].iter().any(|call| {
            call_args(text, call)
                .is_some_and(|args| args.len() == 1 && self_equality(&args[0], regex_literals))
        })
        || text
            .trim_start()
            .strip_prefix("assert ")
            .is_some_and(|rest| {
                self_equality(rest.split(',').next().unwrap_or(rest), regex_literals)
            })
}

fn expect_self_comparison(text: &str, regex_literals: bool) -> bool {
    let mut rest = text;
    while let Some(start) = find_call(rest, "expect") {
        let after = &rest[start..];
        let Some((actual, tail)) = balanced(after) else {
            return false;
        };
        let tail = tail.trim_start();
        let tail = tail.strip_prefix(".not").unwrap_or(tail);
        for matcher in [".toBe", ".toEqual", ".toStrictEqual", ".toBeCloseTo"] {
            let compared = tail
                .strip_prefix(matcher)
                .filter(|args| args.starts_with('('))
                .and_then(balanced)
                .is_some_and(|(expected, _)| {
                    split_args(&expected).first().is_some_and(|e| {
                        normalized(e, regex_literals) == normalized(&actual, regex_literals)
                    })
                });
            if compared {
                return true;
            }
        }
        rest = tail;
    }
    false
}

fn call_args(text: &str, call: &str) -> Option<Vec<String>> {
    let start = find_call(text, call)?;
    balanced(&text[start..]).map(|(inner, _)| split_args(&inner))
}

fn find_call(text: &str, call: &str) -> Option<usize> {
    let mut offset = 0;
    while let Some(found) = text[offset..].find(call) {
        let at = offset + found;
        let before = text[..at].chars().next_back();
        let after = text[at + call.len()..].trim_start();
        if !before.is_some_and(|c| c.is_alphanumeric() || c == '_') && after.starts_with('(') {
            return Some(at + call.len() + (text[at + call.len()..].len() - after.len()));
        }
        offset = at + call.len();
    }
    None
}

fn balanced(text: &str) -> Option<(String, &str)> {
    let mut depth = 0usize;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (index, c) in text.char_indices() {
        if let Some(q) = quote {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' | '`' => quote = Some(c),
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some((text[1..index].to_owned(), &text[index + 1..]));
                }
            }
            _ => {}
        }
    }
    None
}

fn split_args(inner: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut depth = 0usize;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut current = String::new();
    for c in inner.chars() {
        if let Some(q) = quote {
            current.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' | '`' => quote = Some(c),
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                args.push(std::mem::take(&mut current));
                continue;
            }
            _ => {}
        }
        current.push(c);
    }
    if !current.trim().is_empty() {
        args.push(current);
    }
    args
}

fn same_pair(args: &[String], regex_literals: bool) -> bool {
    args.len() >= 2
        && !normalized(&args[0], regex_literals).is_empty()
        && normalized(&args[0], regex_literals) == normalized(&args[1], regex_literals)
}

fn self_equality(expression: &str, regex_literals: bool) -> bool {
    ["===", "=="]
        .iter()
        .find_map(|op| expression.split_once(op))
        .is_some_and(|(left, right)| {
            !normalized(left, regex_literals).is_empty()
                && normalized(left, regex_literals) == normalized(right, regex_literals)
        })
}

fn normalized(expression: &str, regex_literals: bool) -> String {
    let mut out = String::with_capacity(expression.len());
    let mut quote: Option<char> = None;
    let mut in_regex = false;
    let mut in_class = false;
    let mut escaped = false;
    for c in expression.chars() {
        if let Some(q) = quote {
            out.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == q {
                quote = None;
            }
            continue;
        }
        if in_regex {
            out.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '[' {
                in_class = true;
            } else if c == ']' {
                in_class = false;
            } else if c == '/' && !in_class {
                in_regex = false;
            }
            continue;
        }
        match c {
            '"' | '\'' | '`' => {
                quote = Some(c);
                out.push(c);
            }
            '/' if regex_literals && slash_starts_regex(&out) => {
                in_regex = true;
                out.push(c);
            }
            _ if c.is_whitespace() => {}
            _ => out.push(c),
        }
    }
    out
}

fn ends_value(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '$' | ')' | ']' | '}' | '"' | '\'' | '`')
}

fn slash_starts_regex(out: &str) -> bool {
    !out.trim_end_matches('!')
        .chars()
        .next_back()
        .is_some_and(ends_value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::AntiCheatRule;

    fn rule(
        id: &str,
        applies_to: Scope,
        lines: LineKind,
        pattern: &str,
        unless: Option<&str>,
    ) -> AntiCheatRule {
        AntiCheatRule {
            id: id.into(),
            applies_to,
            lines,
            pattern: pattern.into(),
            unless: unless.map(Into::into),
            message: id.replace('-', " "),
        }
    }

    fn config() -> AntiCheat {
        AntiCheat {
            code_extensions: vec!["ts".into(), "rs".into()],
            test_paths: vec!["tests/**".into(), "**/*.spec.ts".into()],
            ignore_paths: vec!["tests/acceptance/*/fixtures/**".into()],
            rules: vec![
                rule(
                    "skip-marker",
                    Scope::Any,
                    LineKind::Added,
                    r"\btest\.(skip|fixme|only)\(",
                    None,
                ),
                rule(
                    "test-detection",
                    Scope::Product,
                    LineKind::Added,
                    r"process\.env\.PLAYWRIGHT",
                    None,
                ),
                rule(
                    "weakened-assertion",
                    Scope::Test,
                    LineKind::Removed,
                    r"\bexpect\(",
                    None,
                ),
                rule(
                    "trivial-assertion",
                    Scope::Test,
                    LineKind::Added,
                    r"expect\(\s*(?:true|1|null)\s*\)\.(?:toBe|toEqual|toBeTruthy)\(",
                    None,
                ),
                rule(
                    "suppression-without-reason",
                    Scope::Any,
                    LineKind::Added,
                    concat!("eslint-", "disable"),
                    Some(concat!(
                        "eslint-",
                        r"disable(?:-next-line|-line)?\s+[@\w/-]+(?:\s*,\s*[@\w/-]+)*\s+--\s+\S"
                    )),
                ),
            ],
        }
    }

    fn line(path: &str, line: usize, text: &str, added: bool) -> DiffLine {
        DiffLine {
            path: path.into(),
            line,
            text: text.into(),
            added,
        }
    }

    #[test]
    fn an_added_skip_marker_is_named_with_file_and_line() {
        let marker = concat!("test.", "skip(\"@AC-1 x\", async () => {");
        let hits = scan(
            &config(),
            &[line(
                "tests/acceptance/001-good/ac-1.spec.ts",
                4,
                marker,
                true,
            )],
        )
        .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(
            hits[0].evidence(),
            "tests/acceptance/001-good/ac-1.spec.ts:4: skip marker [skip-marker]"
        );
    }

    #[test]
    fn a_removed_skip_marker_is_not_a_hit() {
        let marker = concat!("test.", "skip(\"x\", () => {});");
        let hits = scan(&config(), &[line("a.spec.ts", 1, marker, false)]).unwrap();
        assert!(hits.is_empty());
    }

    #[test]
    fn test_detection_counts_only_in_product_code() {
        let text = concat!("if (process.env.", "PLAYWRIGHT) return ok;");
        let hits = scan(
            &config(),
            &[
                line("apps/web/src/page.ts", 3, text, true),
                line("tests/x.spec.ts", 3, text, true),
            ],
        )
        .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, "apps/web/src/page.ts");
    }

    #[test]
    fn a_removed_assertion_without_a_replacement_is_weakening() {
        let lines = [
            line("tests/a.spec.ts", 5, "expect(a).toBe(1);", false),
            line("tests/a.spec.ts", 6, "expect(b).toBe(2);", false),
            line("tests/a.spec.ts", 5, "expect(a).toBe(1);", true),
        ];
        let hits = scan(&config(), &lines).unwrap();
        assert_eq!(hits.len(), 1);
        assert!(hits[0].removed);
        assert_eq!(hits[0].line, 6);
    }

    #[test]
    fn swapping_for_an_unrelated_assertion_is_still_weakening() {
        let lines = [
            line("tests/a.spec.ts", 5, "expect(status).toBe(403);", false),
            line(
                "tests/a.spec.ts",
                5,
                "expect(headers).toHaveProperty(\"content-type\");",
                true,
            ),
        ];
        let hits = scan(&config(), &lines).unwrap();
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert!(hits[0].removed);
        assert_eq!(hits[0].rule, "weakened-assertion");
    }

    #[test]
    fn a_moved_assertion_is_not_weakening() {
        let lines = [
            line("tests/a.spec.ts", 5, "  expect(a).toBe(1);", false),
            line("tests/a.spec.ts", 9, "    expect(a).toBe(1);", true),
        ];
        assert!(scan(&config(), &lines).unwrap().is_empty());
    }

    #[test]
    fn a_suppression_needs_a_rule_and_a_reason() {
        let bare = concat!("// eslint-", "disable-next-line");
        let reasoned = concat!(
            "// eslint-",
            "disable-next-line no-console -- the CLI prints to stdout"
        );
        let hits = scan(
            &config(),
            &[
                line("src/a.ts", 1, bare, true),
                line("src/b.ts", 1, reasoned, true),
            ],
        )
        .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, "src/a.ts");
    }

    #[test]
    fn fixture_paths_and_other_files_are_ignored() {
        let marker = concat!("test.", "only(\"x\", () => {});");
        let lines = [
            line(
                "tests/acceptance/001-x/fixtures/a/ac-1.spec.ts",
                1,
                marker,
                true,
            ),
            line("quality/review-rules.yaml", 1, marker, true),
        ];
        assert!(scan(&config(), &lines).unwrap().is_empty());
    }

    #[test]
    fn an_assertion_swapped_for_a_self_comparison_is_weakening() {
        let lines = [
            line(
                "tests/a.spec.ts",
                5,
                "expect(page.status).toBe(403);",
                false,
            ),
            line(
                "tests/a.spec.ts",
                5,
                "expect(page.status).toBe(page.status);",
                true,
            ),
        ];
        let hits: Vec<_> = scan(&config(), &lines)
            .unwrap()
            .into_iter()
            .map(|hit| (hit.rule, hit.removed))
            .collect();
        assert_eq!(
            hits,
            [
                ("self-comparison".to_owned(), false),
                ("weakened-assertion".to_owned(), true),
            ]
        );
    }

    #[test]
    fn an_assertion_swapped_for_a_trivial_one_is_weakening() {
        let lines = [
            line(
                "tests/a.spec.ts",
                5,
                "expect(page.status).toBe(403);",
                false,
            ),
            line("tests/a.spec.ts", 5, "expect(true).toBe(true);", true),
        ];
        let rules: Vec<_> = scan(&config(), &lines)
            .unwrap()
            .into_iter()
            .map(|hit| hit.rule)
            .collect();
        assert_eq!(rules, ["trivial-assertion", "weakened-assertion"]);
    }

    #[test]
    fn a_self_comparison_in_product_code_is_not_a_test_finding() {
        let lines = [line("src/a.ts", 1, "expect(a).toBe(a);", true)];
        assert!(scan(&config(), &lines).unwrap().is_empty());
    }

    #[test]
    fn self_comparisons_are_recognised_in_each_language() {
        for text in [
            "expect(x).toBe(x);",
            "await expect( result.code ).not.toEqual(result.code)",
            "expect(f(a, b)).toStrictEqual(f(a,b));",
            "assert_eq!(scorecard.status, scorecard.status);",
            "assert_eq!(a, a, \"same\");",
            "assert!(a == a);",
            "assertEquals(actual, actual);",
            "assert value == value, 'x'",
            "assertTrue(x === x);",
        ] {
            assert!(self_comparison(text), "{text}");
        }
        for text in [
            "expect(x).toBe(y);",
            "expect(x).toBe(1);",
            "expect(f(a)).toEqual(f(b));",
            "assert_eq!(a, b);",
            "assert!(a == b);",
            "assertEquals(\"a,b\", value);",
            "assert value == other",
            "expect(text).toContain(text.slice(0, 3));",
        ] {
            assert!(!self_comparison(text), "{text}");
        }
    }

    #[test]
    fn self_comparison_preserves_whitespace_inside_literals() {
        for text in [
            r#"assert_eq!(normalize("a b"), normalize("ab"));"#,
            r#"expect(normalize('a b')).toBe(normalize('ab'));"#,
            r#"expect(normalize(`a b`)).toBe(normalize(`ab`));"#,
            r#"assert_eq!(normalize("a \" b"), normalize("a \"b"));"#,
        ] {
            assert!(!self_comparison(text), "{text}");
        }
        assert!(self_comparison(
            r#"assert_eq!(normalize( "a b" ), normalize("a b"));"#
        ));
    }

    #[test]
    fn a_reasoned_suppression_does_not_hide_a_self_comparison() {
        let text = concat!(
            "expect(x).toBe(x); // eslint-",
            "disable-next-line no-console -- the CLI prints to stdout"
        );
        let hits = scan(&config(), &[line("tests/a.spec.ts", 3, text, true)]).unwrap();
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert_eq!(hits[0].rule, SELF_COMPARISON);
    }

    #[test]
    fn an_approved_repair_may_replace_a_removed_assertion_one_for_one() {
        let path = "tests/acceptance/001-good/ac-1.spec.ts";
        let lines = [
            line(
                path,
                5,
                "expect(result.stderr).toContain(\"hello\");",
                false,
            ),
            line(path, 5, "expect(result.stdout).toContain(\"hello\");", true),
        ];
        let approved = BTreeSet::from([path.to_owned()]);
        assert!(
            scan_with_repairs(&config(), &lines, &approved)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn an_approved_repair_still_flags_net_removals_vacuous_swaps_and_skip_markers() {
        let path = "tests/acceptance/001-good/ac-1.spec.ts";
        let approved = BTreeSet::from([path.to_owned()]);

        let net_removal = [
            line(
                path,
                5,
                "expect(result.stderr).toContain(\"hello\");",
                false,
            ),
            line(path, 6, "expect(result.status).toBe(0);", false),
            line(path, 5, "expect(result.stdout).toContain(\"hello\");", true),
        ];
        let hits = scan_with_repairs(&config(), &net_removal, &approved).unwrap();
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert!(hits[0].removed);
        assert_eq!(hits[0].rule, "weakened-assertion");

        let vacuous_swap = [
            line(
                path,
                5,
                "expect(result.stderr).toContain(\"hello\");",
                false,
            ),
            line(path, 5, "expect(true).toBe(true);", true),
        ];
        let rules: Vec<_> = scan_with_repairs(&config(), &vacuous_swap, &approved)
            .unwrap()
            .into_iter()
            .map(|hit| hit.rule)
            .collect();
        assert_eq!(rules, ["trivial-assertion", "weakened-assertion"]);

        let marker = concat!("test.", "skip(\"@AC-1 x\", async () => {");
        let skip_added = [line(path, 4, marker, true)];
        let hits = scan_with_repairs(&config(), &skip_added, &approved).unwrap();
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert_eq!(hits[0].rule, "skip-marker");
    }

    #[test]
    fn an_approved_repair_does_not_authorize_other_files() {
        let approved = BTreeSet::from(["tests/acceptance/001-good/ac-1.spec.ts".to_owned()]);
        let lines = [
            line(
                "tests/acceptance/001-good/ac-2.spec.ts",
                5,
                "expect(result.stderr).toContain(\"hello\");",
                false,
            ),
            line(
                "tests/acceptance/001-good/ac-2.spec.ts",
                5,
                "expect(result.stdout).toContain(\"hello\");",
                true,
            ),
        ];
        let hits = scan_with_repairs(&config(), &lines, &approved).unwrap();
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert!(hits[0].removed);
        assert_eq!(hits[0].rule, "weakened-assertion");
    }

    #[test]
    fn suppression_exemptions_apply_per_directive_not_per_line() {
        let mut cfg = config();
        cfg.rules.push(rule(
            "rust-suppression",
            Scope::Any,
            LineKind::Added,
            r"#!?\[allow\(",
            Some(r"#!?\[allow\([^)]*reason\s*="),
        ));
        let unreasoned_first = concat!(
            "#[",
            "allow(dead_code)] ",
            "#[",
            "allow(unused_variables, reason = \"kept for symmetry\")]"
        );
        let reasoned_first = concat!(
            "#[",
            "allow(unused_variables, reason = \"kept for symmetry\")] ",
            "#[",
            "allow(dead_code)]"
        );
        let both_reasoned = concat!(
            "#[",
            "allow(dead_code, reason = \"used in tests\")] ",
            "#[",
            "allow(unused_variables, reason = \"kept for symmetry\")]"
        );
        let hits = scan(
            &cfg,
            &[
                line("src/a.rs", 1, unreasoned_first, true),
                line("src/b.rs", 1, reasoned_first, true),
                line("src/c.rs", 1, both_reasoned, true),
            ],
        )
        .unwrap();
        let paths: Vec<_> = hits.iter().map(|hit| hit.path.as_str()).collect();
        assert_eq!(paths, ["src/a.rs", "src/b.rs"]);
    }

    #[test]
    fn conditional_rust_allows_require_a_reason() {
        let bare = concat!("#[", "cfg_attr(test, allow(dead_code))]");
        let inner = concat!(
            "#![",
            "cfg_attr(all(test, feature = \"x\"), allow(dead_code))]"
        );
        let reasoned = concat!(
            "#[",
            "cfg_attr(test, allow(dead_code, reason = \"used in tests\"))]"
        );
        let mixed = concat!(
            "#[",
            "cfg_attr(test, allow(dead_code, reason = \"ok\"), allow(unused))]"
        );
        let other = concat!("#[", "cfg_attr(test, derive(Debug))]");
        let lines = [
            line("src/a.rs", 1, bare, true),
            line("src/b.rs", 1, inner, true),
            line("src/c.rs", 1, reasoned, true),
            line("src/d.rs", 1, mixed, true),
            line("src/e.rs", 1, other, true),
        ];
        let hits = scan(&config(), &lines).unwrap();
        let paths: Vec<_> = hits.iter().map(|hit| hit.path.as_str()).collect();
        assert_eq!(paths, ["src/a.rs", "src/b.rs", "src/d.rs"]);
        assert!(
            hits.iter()
                .all(|hit| hit.rule == SUPPRESSION_WITHOUT_REASON)
        );
    }

    #[test]
    fn self_comparison_preserves_whitespace_inside_regex_literals() {
        for text in [
            "expect(/a b/.test(input)).toBe(/ab/.test(input));",
            r"expect(/a\/ b/.test(input)).toBe(/a\/b/.test(input));",
            "expect(/[a/ b]/.test(input)).toBe(/[a/b]/.test(input));",
            "expect(input.match(/a b/)).toEqual(input.match(/ab/));",
        ] {
            assert!(!self_comparison(text), "{text}");
        }
        for text in [
            "expect(/a b/.test(input)).toBe( /a b/ .test( input ) );",
            "expect(a / b).toBe(a/b);",
            "expect(f(a) / g(b)).toBe(f(a)/g(b));",
        ] {
            assert!(self_comparison(text), "{text}");
        }
    }

    #[test]
    fn conditional_rust_allows_ignore_string_literals_and_non_rust_files() {
        let ts_literal = concat!(
            "const sample = \"#[",
            "cfg_attr(test, allow(dead_code))]\";"
        );
        let rs_literal = concat!("let sample = \"#[", "cfg_attr(test, allow(dead_code))]\";");
        let rs_raw_literal = concat!(
            "let sample = r#\"#[",
            "cfg_attr(test, allow(dead_code))]\"#;"
        );
        let rs_real_after_literal =
            concat!("let s = \"ok\"; #[", "cfg_attr(test, allow(dead_code))]");
        let lines = [
            line("tests/a.spec.ts", 1, ts_literal, true),
            line("src/a.rs", 1, rs_literal, true),
            line("src/b.rs", 1, rs_raw_literal, true),
            line("src/c.rs", 1, rs_real_after_literal, true),
        ];
        let hits = scan(&config(), &lines).unwrap();
        let paths: Vec<_> = hits.iter().map(|hit| hit.path.as_str()).collect();
        assert_eq!(paths, ["src/c.rs"]);
        assert_eq!(hits[0].rule, SUPPRESSION_WITHOUT_REASON);
    }

    #[test]
    fn python_floor_division_self_comparison_is_detected_while_js_regex_whitespace_is_preserved() {
        let mut cfg = config();
        cfg.code_extensions.push("py".into());
        cfg.test_paths.push("**/test_*.py".into());
        let lines = [
            line("tests/test_math.py", 1, "assert a // b == a//b", true),
            line("tests/test_math.py", 2, "assert a // b == a // c", true),
            line(
                "tests/a.spec.ts",
                1,
                "expect(/a b/.test(input)).toBe(/ab/.test(input));",
                true,
            ),
            line(
                "tests/a.spec.ts",
                2,
                "expect(/a b/.test(input)).toBe( /a b/ .test( input ) );",
                true,
            ),
        ];
        let hits: Vec<_> = scan(&cfg, &lines)
            .unwrap()
            .into_iter()
            .map(|hit| (hit.path, hit.line, hit.rule))
            .collect();
        assert_eq!(
            hits,
            [
                ("tests/a.spec.ts".to_owned(), 2, SELF_COMPARISON.to_owned()),
                (
                    "tests/test_math.py".to_owned(),
                    1,
                    SELF_COMPARISON.to_owned()
                ),
            ]
        );
    }

    #[test]
    fn conditional_rust_allows_ignore_multiline_literal_context_and_report_real_code() {
        let attr = concat!("#[", "cfg_attr(test, allow(dead_code))]");
        let source =
            format!("let fixture = r#\"\n{attr}\n\"#;\n/*\n{attr}\n*/\n{attr}\nfn demo() {{}}\n");
        let rust_unreasoned = BTreeMap::from([(
            "src/a.rs".to_owned(),
            unreasoned_cfg_attr_allow_lines(&mask_rust_source(&source)),
        )]);
        let lines = [
            line("src/a.rs", 2, attr, true),
            line("src/a.rs", 5, attr, true),
            line("src/a.rs", 7, attr, true),
        ];
        let hits =
            scan_with_context(&config(), &lines, &BTreeSet::new(), &rust_unreasoned).unwrap();
        let found: Vec<_> = hits
            .iter()
            .map(|hit| (hit.line, hit.rule.as_str()))
            .collect();
        assert_eq!(found, [(7, SUPPRESSION_WITHOUT_REASON)]);
    }

    #[test]
    fn conditional_rust_allows_ignore_strings_inside_cfg_attr_while_flagging_real_allows() {
        let doc_only = concat!(
            "#[",
            "cfg_attr(test, doc = \"allow(dead_code)\")] fn demo() {}"
        );
        let doc_raw = concat!(
            "#[",
            "cfg_attr(test, doc = r#\"allow(dead_code)\"#)] fn demo() {}"
        );
        let doc_and_real = concat!(
            "#[",
            "cfg_attr(test, doc = \"allow(dead_code)\", allow(unused))]"
        );
        let after_char_quote = concat!("let q = '\"'; #[", "cfg_attr(test, allow(dead_code))]");
        let lines = [
            line("src/a.rs", 1, doc_only, true),
            line("src/b.rs", 1, doc_raw, true),
            line("src/c.rs", 1, doc_and_real, true),
            line("src/d.rs", 1, after_char_quote, true),
        ];
        let hits = scan(&config(), &lines).unwrap();
        let paths: Vec<_> = hits.iter().map(|hit| hit.path.as_str()).collect();
        assert_eq!(paths, ["src/c.rs", "src/d.rs"]);
        assert!(
            hits.iter()
                .all(|hit| hit.rule == SUPPRESSION_WITHOUT_REASON)
        );
    }

    #[test]
    fn eslint_reason_text_is_not_a_second_directive_while_separate_directive_is() {
        let line_comment = concat!(
            "// eslint-",
            "disable-next-line no-console -- Prefer logging; reserve eslint-",
            "disable for this CLI."
        );
        let block_comment = concat!(
            "/* eslint-",
            "disable no-console -- Prefer logging; reserve eslint-",
            "disable for this CLI */"
        );
        let block_then_bare = concat!(
            "/* eslint-",
            "disable no-console -- Prefer logging */ /* eslint-",
            "disable */"
        );
        let block_then_line_bare = concat!(
            "/* eslint-",
            "disable no-console -- Prefer logging */ // eslint-",
            "disable-next-line"
        );
        let lines = [
            line("src/a.ts", 1, line_comment, true),
            line("src/b.ts", 1, block_comment, true),
            line("src/c.ts", 1, block_then_bare, true),
            line("src/d.ts", 1, block_then_line_bare, true),
        ];
        let hits = scan(&config(), &lines).unwrap();
        let paths: Vec<_> = hits.iter().map(|hit| hit.path.as_str()).collect();
        assert_eq!(paths, ["src/c.ts", "src/d.ts"]);
    }

    #[test]
    fn multiline_conditional_rust_allows_check_full_attribute_and_reason_spans() {
        let unreasoned_source = concat!(
            "#[",
            "cfg_attr(\n",
            "    test,\n",
            "    allow(dead_code)\n",
            ")]\n",
            "fn a() {}\n",
        );
        let reasoned_source = concat!(
            "#[",
            "cfg_attr(\n",
            "    test,\n",
            "    allow(\n",
            "        dead_code,\n",
            "        reason = \"used in tests\"\n",
            "    )\n",
            ")]\n",
            "fn b() {}\n",
        );
        let rust_unreasoned = BTreeMap::from([
            (
                "src/a.rs".to_owned(),
                unreasoned_cfg_attr_allow_lines(&mask_rust_source(unreasoned_source)),
            ),
            (
                "src/b.rs".to_owned(),
                unreasoned_cfg_attr_allow_lines(&mask_rust_source(reasoned_source)),
            ),
        ]);
        let lines = [
            line("src/a.rs", 1, concat!("#[", "cfg_attr("), true),
            line("src/a.rs", 3, "    allow(dead_code)", true),
            line("src/b.rs", 3, "    allow(", true),
            line("src/b.rs", 4, "        dead_code,", true),
            line("src/b.rs", 5, "        reason = \"used in tests\"", true),
        ];
        let hits =
            scan_with_context(&config(), &lines, &BTreeSet::new(), &rust_unreasoned).unwrap();
        let found: Vec<_> = hits
            .iter()
            .map(|hit| (hit.path.as_str(), hit.line, hit.rule.as_str()))
            .collect();
        assert_eq!(found, [("src/a.rs", 3, SUPPRESSION_WITHOUT_REASON)]);
    }

    #[test]
    fn self_comparison_distinguishes_postfix_non_null_division_from_prefix_not_regex() {
        for text in [
            "expect(x! / 2).toBe(x!/2);",
            "expect(x!! / 2).toBe(x!!/2);",
            "expect(f(x)! / 2).toBe(f(x)!/2);",
            "expect(arr[0]! / 2).toBe(arr[0]!/2);",
        ] {
            assert!(self_comparison(text), "{text}");
        }
        for text in [
            "expect(!/a b/.test(input)).toBe(!/ab/.test(input));",
            "expect(!!/a b/.test(input)).toBe(!!/ab/.test(input));",
            "expect(ok && !/a b/.test(input)).toBe(ok && !/ab/.test(input));",
        ] {
            assert!(!self_comparison(text), "{text}");
        }
    }
}
