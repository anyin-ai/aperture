pub const SPECS: &str = "specs";
pub const ACCEPTANCE: &str = "tests/acceptance";
pub const HARNESS: &str = "tests/acceptance/_harness";

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SpecDir {
    pub number: String,
    pub slug: String,
    pub name: String,
}

impl SpecDir {
    pub fn parse(name: &str) -> Option<Self> {
        let (number, slug) = name.split_once('-')?;
        if number.len() != 3 || !number.bytes().all(|b| b.is_ascii_digit()) || slug.is_empty() {
            return None;
        }
        Some(Self {
            number: number.to_owned(),
            slug: slug.to_owned(),
            name: name.to_owned(),
        })
    }

    pub fn is_valid_slug(slug: &str) -> bool {
        let bytes = slug.as_bytes();
        if bytes.is_empty() || !bytes[0].is_ascii_lowercase() || bytes[bytes.len() - 1] == b'-' {
            return false;
        }
        let mut prev_hyphen = false;
        for &byte in bytes {
            if byte == b'-' {
                if prev_hyphen {
                    return false;
                }
                prev_hyphen = true;
            } else if byte.is_ascii_lowercase() || byte.is_ascii_digit() {
                prev_hyphen = false;
            } else {
                return false;
            }
        }
        true
    }

    pub fn has_valid_slug(&self) -> bool {
        Self::is_valid_slug(&self.slug)
    }

    pub fn matches(&self, reference: &str) -> bool {
        reference == self.name || reference == self.slug || reference == self.number
    }

    pub fn dir(&self) -> String {
        format!("{SPECS}/{}", self.name)
    }

    pub fn file(&self, name: &str) -> String {
        format!("{SPECS}/{}/{name}", self.name)
    }

    pub fn spec(&self) -> String {
        self.file("spec.md")
    }

    pub fn plan(&self) -> String {
        self.file("plan.md")
    }

    pub fn lock(&self) -> String {
        self.file("acceptance.lock")
    }

    pub fn verification(&self) -> String {
        self.file("verification.md")
    }

    pub fn disputes(&self) -> String {
        self.file("disputes.md")
    }

    pub fn tests(&self) -> String {
        format!("{ACCEPTANCE}/{}", self.name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_validates_three_digit_prefix_and_slug_rules() {
        let spec = SpecDir::parse("001-good-slug").unwrap();
        assert_eq!(spec.number, "001");
        assert_eq!(spec.slug, "good-slug");
        assert!(spec.has_valid_slug());
        assert!(spec.matches("001"));
        assert!(spec.matches("good-slug"));
        assert!(spec.matches("001-good-slug"));
        assert_eq!(spec.lock(), "specs/001-good-slug/acceptance.lock");
        assert_eq!(spec.tests(), "tests/acceptance/001-good-slug");

        let unsafe_slug = SpecDir::parse("002-*").unwrap();
        assert!(!unsafe_slug.has_valid_slug());
        assert!(SpecDir::parse("12-short").is_none());
        assert!(SpecDir::parse("001-").is_none());
    }
}
