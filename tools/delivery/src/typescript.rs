use std::collections::BTreeMap;
use std::ops::Range;

pub struct Code {
    pub text: String,
    literals: BTreeMap<usize, usize>,
}

impl Code {
    pub fn literal(&self, open: usize) -> Option<Range<usize>> {
        self.literals.get(&open).map(|&end| open + 1..end - 1)
    }
}

const REGEX_AFTER: &[&str] = &[
    "await",
    "case",
    "delete",
    "do",
    "else",
    "in",
    "instanceof",
    "new",
    "of",
    "return",
    "throw",
    "typeof",
    "void",
    "yield",
];

struct Template {
    open: usize,
    depth: usize,
}

struct Scanner<'a> {
    bytes: &'a [u8],
    out: Vec<u8>,
    literals: BTreeMap<usize, usize>,
    templates: Vec<Template>,
    regex_allowed: bool,
}

pub fn code(source: &str) -> Code {
    let mut scanner = Scanner {
        bytes: source.as_bytes(),
        out: source.as_bytes().to_vec(),
        literals: BTreeMap::new(),
        templates: Vec::new(),
        regex_allowed: true,
    };
    scanner.run();
    let text = String::from_utf8(scanner.out).unwrap_or_default();
    Code {
        text,
        literals: scanner.literals,
    }
}

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$' || byte >= 0x80
}

impl Scanner<'_> {
    fn at(&self, index: usize) -> Option<u8> {
        self.bytes.get(index).copied()
    }

    fn blank(&mut self, range: Range<usize>) {
        for byte in &mut self.out[range] {
            if *byte != b'\n' {
                *byte = b' ';
            }
        }
    }

    fn run(&mut self) {
        let mut index = 0;
        while let Some(byte) = self.at(index) {
            index = match (byte, self.at(index + 1)) {
                (b'/', Some(b'/')) => self.line_comment(index),
                (b'/', Some(b'*')) => self.block_comment(index),
                (b'"' | b'\'', _) => self.quoted(index),
                (b'`', _) => self.template_text(index, index + 1),
                (b'/', _) if self.regex_allowed => self.regex(index),
                (b'{', _) => {
                    if let Some(template) = self.templates.last_mut() {
                        template.depth += 1;
                    }
                    self.regex_allowed = true;
                    index + 1
                }
                (b'}', _) => match self.templates.pop() {
                    Some(template) if template.depth == 0 => {
                        self.template_text(template.open, index + 1)
                    }
                    Some(mut template) => {
                        template.depth -= 1;
                        self.templates.push(template);
                        self.regex_allowed = true;
                        index + 1
                    }
                    None => {
                        self.regex_allowed = true;
                        index + 1
                    }
                },
                _ if is_word(byte) => self.word(index),
                _ if byte.is_ascii_whitespace() => index + 1,
                _ => {
                    self.regex_allowed = !matches!(byte, b')' | b']');
                    index + 1
                }
            };
        }
    }

    fn line_comment(&mut self, start: usize) -> usize {
        let end = self.bytes[start..]
            .iter()
            .position(|&byte| byte == b'\n')
            .map_or(self.bytes.len(), |offset| start + offset);
        self.blank(start..end);
        end
    }

    fn block_comment(&mut self, start: usize) -> usize {
        let end = self.bytes[start + 2..]
            .windows(2)
            .position(|pair| pair == b"*/")
            .map_or(self.bytes.len(), |offset| start + 2 + offset + 2);
        self.blank(start..end);
        end
    }

    fn quoted(&mut self, open: usize) -> usize {
        let quote = self.bytes[open];
        let mut index = open + 1;
        self.regex_allowed = false;
        while let Some(byte) = self.at(index) {
            match byte {
                b'\\' => {
                    if self.at(index + 1) == Some(b'\r') && self.at(index + 2) == Some(b'\n') {
                        index += 3;
                    } else {
                        index += 2;
                    }
                }
                b'\n' => break,
                _ if byte == quote => {
                    self.blank(open + 1..index);
                    self.literals.insert(open, index + 1);
                    return index + 1;
                }
                _ => index += 1,
            }
        }
        let end = index.min(self.bytes.len());
        self.blank(open + 1..end);
        end
    }

    fn template_text(&mut self, open: usize, from: usize) -> usize {
        let mut index = from;
        self.regex_allowed = false;
        while let Some(byte) = self.at(index) {
            match (byte, self.at(index + 1)) {
                (b'\\', _) => index += 2,
                (b'`', _) => {
                    self.blank(from..index);
                    self.literals.insert(open, index + 1);
                    return index + 1;
                }
                (b'$', Some(b'{')) => {
                    self.blank(from..index);
                    self.templates.push(Template { open, depth: 0 });
                    self.regex_allowed = true;
                    return index + 2;
                }
                _ => index += 1,
            }
        }
        let end = index.min(self.bytes.len());
        self.blank(from..end);
        end
    }

    fn regex(&mut self, open: usize) -> usize {
        let mut index = open + 1;
        let mut class = false;
        while let Some(byte) = self.at(index) {
            match byte {
                b'\\' => index += 2,
                b'\n' => break,
                b'[' => {
                    class = true;
                    index += 1;
                }
                b']' => {
                    class = false;
                    index += 1;
                }
                b'/' if !class => {
                    self.blank(open + 1..index);
                    self.regex_allowed = false;
                    return index + 1;
                }
                _ => index += 1,
            }
        }
        self.regex_allowed = true;
        open + 1
    }

    fn word(&mut self, start: usize) -> usize {
        let end = self.bytes[start..]
            .iter()
            .position(|&byte| !is_word(byte))
            .map_or(self.bytes.len(), |offset| start + offset);
        let word = std::str::from_utf8(&self.bytes[start..end]).unwrap_or_default();
        self.regex_allowed = REGEX_AFTER.contains(&word);
        end
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comments_and_literal_contents_are_blanked_and_offsets_kept() {
        let source = "a; // x \"y\"\n/* `z`\n*/ b = 'q/*';\n";
        let code = code(source);
        assert_eq!(code.text.len(), source.len());
        assert_eq!(code.text, "a;         \n      \n   b = '   ';\n");
        let open = source.find('\'').unwrap();
        assert_eq!(&source[code.literal(open).unwrap()], "q/*");
    }

    #[test]
    fn template_expressions_stay_code_and_nest() {
        let source = "x = `a ${ {k: `in ${y}`}.k } b`; // c\nz";
        let code = code(source);
        assert_eq!(code.text, "x = `  ${ {k: `   ${y}`}.k }  `;     \nz");
        assert_eq!(
            &source[code.literal(4).unwrap()],
            "a ${ {k: `in ${y}`}.k } b"
        );
    }

    #[test]
    fn division_is_not_a_regular_expression() {
        let source = "a = b / c / d; e = (f) / 2 // \"\n";
        assert_eq!(code(source).text, "a = b / c / d; e = (f) / 2     \n");
    }

    #[test]
    fn a_regular_expression_after_a_keyword_is_blanked() {
        let source = "return /\"[/]'/.test(s)";
        assert_eq!(code(source).text, "return /     /.test(s)");
    }

    #[test]
    fn multi_byte_characters_keep_the_text_valid() {
        let source = "// é\n\"ü\" ok";
        let code = code(source);
        assert_eq!(code.text.len(), source.len());
        assert!(code.text.ends_with("\" ok"));
    }
}
