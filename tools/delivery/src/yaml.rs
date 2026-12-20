use std::path::Path;

use serde::de::DeserializeOwned;
use serde_json::{Map, Number, Value};
use yaml_rust2::{Yaml, YamlLoader};

use crate::error::{Error, Result};

pub fn load<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let text = crate::error::read(path)?;
    parse(&text).map_err(|error| Error::new(format!("{}: {error}", path.display())))
}

pub fn parse<T: DeserializeOwned>(text: &str) -> std::result::Result<T, String> {
    let documents = YamlLoader::load_from_str(text).map_err(|error| error.to_string())?;
    let value = documents.first().map_or(Ok(Value::Null), to_json)?;
    serde_json::from_value(value).map_err(|error| error.to_string())
}

fn to_json(yaml: &Yaml) -> std::result::Result<Value, String> {
    Ok(match yaml {
        Yaml::Null | Yaml::BadValue => Value::Null,
        Yaml::Boolean(value) => Value::Bool(*value),
        Yaml::Integer(value) => Value::Number(Number::from(*value)),
        Yaml::Real(text) => text
            .parse::<f64>()
            .ok()
            .and_then(Number::from_f64)
            .map_or_else(|| Value::String(text.clone()), Value::Number),
        Yaml::String(text) => Value::String(text.clone()),
        Yaml::Array(items) => Value::Array(
            items
                .iter()
                .map(to_json)
                .collect::<std::result::Result<_, _>>()?,
        ),
        Yaml::Hash(hash) => {
            let mut map = Map::new();
            for (key, value) in hash {
                let key = match key {
                    Yaml::String(text) | Yaml::Real(text) => text.clone(),
                    Yaml::Integer(number) => number.to_string(),
                    Yaml::Boolean(flag) => flag.to_string(),
                    other => return Err(format!("unsupported mapping key {other:?}")),
                };
                map.insert(key, to_json(value)?);
            }
            Value::Object(map)
        }
        Yaml::Alias(_) => return Err("YAML aliases are not supported".to_owned()),
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    #[test]
    fn integer_keys_become_strings() {
        let parsed: BTreeMap<String, BTreeMap<String, u32>> =
            parse("1:\n  score: 70\n2:\n  score: 85\n").unwrap();
        assert_eq!(parsed["2"]["score"], 85);
    }

    #[test]
    fn an_empty_mapping_is_empty() {
        let parsed: BTreeMap<String, Vec<String>> = parse("{}").unwrap();
        assert!(parsed.is_empty());
    }

    #[test]
    fn a_syntax_error_is_reported() {
        assert!(parse::<Value>("a: [1, 2").is_err());
    }
}
