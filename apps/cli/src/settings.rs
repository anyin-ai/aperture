use std::path::{Path, PathBuf};

use aperture_platform::config::{ConfigError, Key, Schema, Sources};
use serde::Deserialize;

pub const SCHEMA: Schema = Schema {
    keys: &[Key::plain("edge.port"), Key::plain("log.level")],
    defaults: "edge:\n  port: 8080\nlog:\n  level: info\n",
};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub edge: Edge,
    pub log: Log,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edge {
    pub port: u16,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Log {
    pub level: LogLevel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    Error,
    Warn,
    Info,
    Debug,
}

pub fn config_file(env: &[(String, String)]) -> Option<PathBuf> {
    let lookup = |name: &str| {
        env.iter()
            .find(|(key, value)| key == name && !value.is_empty())
            .map(|(_, value)| PathBuf::from(value))
    };
    let base =
        lookup("XDG_CONFIG_HOME").or_else(|| lookup("HOME").map(|home| home.join(".config")))?;
    Some(base.join("aperture").join("cli.yaml"))
}

pub fn load(
    flags: Vec<(&'static str, String)>,
    env: Vec<(String, String)>,
    file: Option<&Path>,
) -> Result<Settings, ConfigError> {
    SCHEMA.load(Sources {
        flags,
        env,
        file: file.filter(|path| path.is_file()),
    })
}
