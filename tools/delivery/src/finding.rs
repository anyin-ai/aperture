use std::fmt;

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finding {
    pub check: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    pub message: String,
}

impl Finding {
    pub fn new(check: &'static str, message: impl Into<String>) -> Self {
        Self {
            check,
            location: None,
            message: message.into(),
        }
    }

    pub fn at(mut self, location: impl Into<String>) -> Self {
        self.location = Some(location.into());
        self
    }
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.location {
            Some(location) => write!(f, "error[{}] {location}: {}", self.check, self.message),
            None => write!(f, "error[{}] {}", self.check, self.message),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_finding_prints_its_check_location_and_message() {
        let finding = Finding::new("scenario-trace", "@AC-2 has no acceptance test")
            .at("specs/005-untested/spec.md:20");
        assert_eq!(
            finding.to_string(),
            "error[scenario-trace] specs/005-untested/spec.md:20: @AC-2 has no acceptance test"
        );
    }
}
