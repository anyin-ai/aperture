use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

use config::{Config, File, FileFormat, Map, Value, ValueKind};
use serde::de::DeserializeOwned;

pub const ENV_PREFIX: &str = "APERTURE_";
pub const FILE_SUFFIX: &str = "_FILE";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key {
    pub name: &'static str,
    pub secret: bool,
}

impl Key {
    pub const fn plain(name: &'static str) -> Self {
        Self {
            name,
            secret: false,
        }
    }

    pub const fn secret(name: &'static str) -> Self {
        Self { name, secret: true }
    }

    pub fn env_name(&self) -> String {
        env_name(self.name)
    }

    pub fn file_env_name(&self) -> Option<String> {
        self.secret.then(|| self.env_name() + FILE_SUFFIX)
    }

    pub fn flag_name(&self) -> String {
        format!("--{}", self.name.replace(['.', '_'], "-"))
    }
}

pub fn env_name(key: &str) -> String {
    format!("{ENV_PREFIX}{}", key.replace('.', "_").to_ascii_uppercase())
}

#[derive(Debug, Clone, Copy)]
pub struct Schema {
    pub keys: &'static [Key],
    pub defaults: &'static str,
}

#[derive(Debug, Default)]
pub struct Sources<'a> {
    pub flags: Vec<(&'static str, String)>,
    pub env: Vec<(String, String)>,
    pub file: Option<&'a Path>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ConfigError {
    AmbiguousEnvName {
        env: String,
        keys: Vec<String>,
    },
    UnknownEnv(String),
    EnvAndFileEnv {
        env: String,
        file_env: String,
    },
    UnreadableSecretFile {
        env: String,
        path: String,
        reason: String,
    },
    UnknownFileKey(String),
    UnknownFlag(String),
    SecretOutsideEnv {
        key: String,
        source: &'static str,
    },
    Invalid(String),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AmbiguousEnvName { env, keys } => {
                write!(
                    f,
                    "keys {} share the environment name {env}",
                    keys.join(", ")
                )
            }
            Self::UnknownEnv(name) => write!(f, "unknown configuration variable {name}"),
            Self::EnvAndFileEnv { env, file_env } => {
                write!(f, "set {env} or {file_env}, not both")
            }
            Self::UnreadableSecretFile { env, path, reason } => {
                write!(f, "cannot read the file {path} named by {env}: {reason}")
            }
            Self::UnknownFileKey(key) => write!(f, "unknown configuration key {key} in file"),
            Self::UnknownFlag(key) => write!(f, "unknown configuration flag for key {key}"),
            Self::SecretOutsideEnv { key, source } => write!(
                f,
                "{key} is a secret and may only come from the environment, not from {source}"
            ),
            Self::Invalid(message) => write!(f, "invalid configuration: {message}"),
        }
    }
}

impl std::error::Error for ConfigError {}

impl Schema {
    pub fn check(&self) -> Result<(), ConfigError> {
        let mut by_env: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for key in self.keys {
            for env in std::iter::once(key.env_name()).chain(key.file_env_name()) {
                by_env.entry(env).or_default().push(key.name.to_owned());
            }
        }
        match by_env.into_iter().find(|(_, keys)| keys.len() > 1) {
            Some((env, keys)) => Err(ConfigError::AmbiguousEnvName { env, keys }),
            None => Ok(()),
        }
    }

    fn key(&self, name: &str) -> Option<&Key> {
        self.keys.iter().find(|k| k.name == name)
    }

    pub fn load<T: DeserializeOwned>(&self, sources: Sources<'_>) -> Result<T, ConfigError> {
        self.check()?;
        let mut builder =
            Config::builder().add_source(File::from_str(self.defaults, FileFormat::Yaml));

        if let Some(path) = sources.file {
            let file = Config::builder()
                .add_source(File::from(path).format(FileFormat::Yaml))
                .build()
                .map_err(invalid)?;
            for name in leaf_keys(&file) {
                match self.key(&name) {
                    None => return Err(ConfigError::UnknownFileKey(name)),
                    Some(key) if key.secret => {
                        return Err(ConfigError::SecretOutsideEnv {
                            key: name,
                            source: "the file",
                        });
                    }
                    Some(_) => {}
                }
            }
            builder = builder.add_source(File::from(path).format(FileFormat::Yaml));
        }

        let mut env: Vec<_> = sources
            .env
            .into_iter()
            .filter(|(name, _)| name.starts_with(ENV_PREFIX))
            .collect();
        env.sort();
        for (name, value) in &env {
            let (key, value) = self.resolve_env(name, value, &env)?;
            builder = builder.set_override(key.name, value).map_err(invalid)?;
        }

        for (name, value) in sources.flags {
            match self.key(name) {
                None => return Err(ConfigError::UnknownFlag(name.to_owned())),
                Some(key) if key.secret => {
                    return Err(ConfigError::SecretOutsideEnv {
                        key: name.to_owned(),
                        source: "a flag",
                    });
                }
                Some(_) => builder = builder.set_override(name, value).map_err(invalid)?,
            }
        }

        builder
            .build()
            .and_then(Config::try_deserialize)
            .map_err(invalid)
    }

    fn resolve_env(
        &self,
        name: &str,
        value: &str,
        env: &[(String, String)],
    ) -> Result<(&Key, String), ConfigError> {
        if let Some(key) = self.keys.iter().find(|k| k.env_name() == name) {
            return Ok((key, value.to_owned()));
        }
        let key = self
            .keys
            .iter()
            .find(|k| k.file_env_name().as_deref() == Some(name))
            .ok_or_else(|| ConfigError::UnknownEnv(name.to_owned()))?;
        let direct = key.env_name();
        if env.iter().any(|(other, _)| *other == direct) {
            return Err(ConfigError::EnvAndFileEnv {
                env: direct,
                file_env: name.to_owned(),
            });
        }
        let content =
            std::fs::read_to_string(value).map_err(|error| ConfigError::UnreadableSecretFile {
                env: name.to_owned(),
                path: value.to_owned(),
                reason: error.to_string(),
            })?;
        Ok((key, content.trim_end_matches(['\r', '\n']).to_owned()))
    }
}

fn invalid(error: config::ConfigError) -> ConfigError {
    ConfigError::Invalid(error.to_string())
}

fn leaf_keys(config: &Config) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    if let Ok(table) = config.clone().try_deserialize::<Map<String, Value>>() {
        collect("", &table, &mut out);
    }
    out
}

fn collect(prefix: &str, table: &Map<String, Value>, out: &mut BTreeSet<String>) {
    for (name, value) in table {
        let path = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}.{name}")
        };
        match &value.kind {
            ValueKind::Table(inner) => collect(&path, inner, out),
            _ => {
                out.insert(path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;
    use std::io::Write;

    #[derive(Debug, Deserialize, PartialEq)]
    #[serde(deny_unknown_fields)]
    struct Sample {
        edge: Edge,
        database: Database,
        log: Log,
    }

    #[derive(Debug, Deserialize, PartialEq)]
    #[serde(deny_unknown_fields)]
    struct Edge {
        port: u16,
    }

    #[derive(Debug, Deserialize, PartialEq)]
    #[serde(deny_unknown_fields)]
    struct Database {
        url: String,
    }

    #[derive(Debug, Deserialize, PartialEq)]
    #[serde(deny_unknown_fields)]
    struct Log {
        level: String,
    }

    const KEYS: &[Key] = &[
        Key::plain("edge.port"),
        Key::secret("database.url"),
        Key::plain("log.level"),
    ];

    const SCHEMA: Schema = Schema {
        keys: KEYS,
        defaults: "edge:\n  port: 8080\ndatabase:\n  url: ''\nlog:\n  level: info\n",
    };

    fn yaml(body: &str) -> tempfile::NamedTempFile {
        let mut file = tempfile::Builder::new().suffix(".yaml").tempfile().unwrap();
        file.write_all(body.as_bytes()).unwrap();
        file
    }

    fn env(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    fn load(sources: Sources<'_>) -> Result<Sample, ConfigError> {
        SCHEMA.load(sources)
    }

    #[test]
    fn env_names_join_segments_with_one_underscore() {
        assert_eq!(env_name("database.url"), "APERTURE_DATABASE_URL");
        assert_eq!(env_name("edge.port"), "APERTURE_EDGE_PORT");
        assert_eq!(env_name("log.level"), "APERTURE_LOG_LEVEL");
    }

    #[test]
    fn flag_names_use_dashes() {
        assert_eq!(Key::plain("database.url").flag_name(), "--database-url");
        assert_eq!(Key::plain("edge.port").flag_name(), "--edge-port");
    }

    #[test]
    fn defaults_apply_when_nothing_is_set() {
        let loaded = load(Sources::default()).unwrap();
        assert_eq!(loaded.edge.port, 8080);
        assert_eq!(loaded.log.level, "info");
    }

    #[test]
    fn file_beats_default() {
        let file = yaml("edge:\n  port: 9000\n");
        let loaded = load(Sources {
            file: Some(file.path()),
            ..Sources::default()
        })
        .unwrap();
        assert_eq!(loaded.edge.port, 9000);
    }

    #[test]
    fn env_beats_file() {
        let file = yaml("edge:\n  port: 9000\n");
        let loaded = load(Sources {
            file: Some(file.path()),
            env: env(&[("APERTURE_EDGE_PORT", "9100")]),
            ..Sources::default()
        })
        .unwrap();
        assert_eq!(loaded.edge.port, 9100);
    }

    #[test]
    fn flag_beats_env() {
        let loaded = load(Sources {
            env: env(&[("APERTURE_EDGE_PORT", "9100")]),
            flags: vec![("edge.port", "9200".to_owned())],
            ..Sources::default()
        })
        .unwrap();
        assert_eq!(loaded.edge.port, 9200);
    }

    #[test]
    fn secret_comes_from_env() {
        let loaded = load(Sources {
            env: env(&[("APERTURE_DATABASE_URL", "postgres://db/aperture")]),
            ..Sources::default()
        })
        .unwrap();
        assert_eq!(loaded.database.url, "postgres://db/aperture");
    }

    fn secret_file(body: &str) -> tempfile::NamedTempFile {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        file.write_all(body.as_bytes()).unwrap();
        file
    }

    #[test]
    fn secret_file_names_are_the_env_name_with_file() {
        assert_eq!(
            Key::secret("database.url").file_env_name(),
            Some("APERTURE_DATABASE_URL_FILE".to_owned())
        );
        assert_eq!(Key::plain("edge.port").file_env_name(), None);
    }

    #[test]
    fn secret_comes_from_the_file_its_file_variable_names() {
        let secret = secret_file("postgres://db/aperture\n");
        let path = secret.path().to_str().unwrap();
        let loaded = load(Sources {
            env: env(&[("APERTURE_DATABASE_URL_FILE", path)]),
            ..Sources::default()
        })
        .unwrap();
        assert_eq!(loaded.database.url, "postgres://db/aperture");
    }

    #[test]
    fn secret_file_keeps_inner_whitespace() {
        let secret = secret_file(" a b\r\n\n");
        let path = secret.path().to_str().unwrap();
        let loaded = load(Sources {
            env: env(&[("APERTURE_DATABASE_URL_FILE", path)]),
            ..Sources::default()
        })
        .unwrap();
        assert_eq!(loaded.database.url, " a b");
    }

    #[test]
    fn secret_set_both_directly_and_by_file_fails() {
        let secret = secret_file("postgres://db/aperture");
        let path = secret.path().to_str().unwrap();
        let error = load(Sources {
            env: env(&[
                ("APERTURE_DATABASE_URL", "postgres://other"),
                ("APERTURE_DATABASE_URL_FILE", path),
            ]),
            ..Sources::default()
        })
        .unwrap_err();
        assert_eq!(
            error,
            ConfigError::EnvAndFileEnv {
                env: "APERTURE_DATABASE_URL".into(),
                file_env: "APERTURE_DATABASE_URL_FILE".into(),
            }
        );
        assert_eq!(
            error.to_string(),
            "set APERTURE_DATABASE_URL or APERTURE_DATABASE_URL_FILE, not both"
        );
    }

    #[test]
    fn unreadable_secret_file_fails_and_names_the_variable() {
        let error = load(Sources {
            env: env(&[("APERTURE_DATABASE_URL_FILE", "/nonexistent/db-url")]),
            ..Sources::default()
        })
        .unwrap_err();
        match error {
            ConfigError::UnreadableSecretFile { env, path, .. } => {
                assert_eq!(env, "APERTURE_DATABASE_URL_FILE");
                assert_eq!(path, "/nonexistent/db-url");
            }
            other => panic!("unexpected error {other:?}"),
        }
    }

    #[test]
    fn plain_key_has_no_file_variable() {
        let error = load(Sources {
            env: env(&[("APERTURE_EDGE_PORT_FILE", "/run/secrets/port")]),
            ..Sources::default()
        })
        .unwrap_err();
        assert_eq!(
            error,
            ConfigError::UnknownEnv("APERTURE_EDGE_PORT_FILE".into())
        );
    }

    #[test]
    fn key_sharing_an_env_name_with_a_secret_file_variable_is_refused() {
        const CLASH: Schema = Schema {
            keys: &[Key::secret("database.url"), Key::plain("database.url_file")],
            defaults: "",
        };
        assert_eq!(
            CLASH.check(),
            Err(ConfigError::AmbiguousEnvName {
                env: "APERTURE_DATABASE_URL_FILE".into(),
                keys: vec!["database.url".into(), "database.url_file".into()],
            })
        );
    }

    #[test]
    fn unrelated_env_is_ignored() {
        let loaded = load(Sources {
            env: env(&[("HOME", "/root"), ("APERTUREX", "1")]),
            ..Sources::default()
        })
        .unwrap();
        assert_eq!(loaded.edge.port, 8080);
    }

    #[test]
    fn unknown_env_key_fails() {
        let error = load(Sources {
            env: env(&[("APERTURE_EDGE_PROT", "1")]),
            ..Sources::default()
        })
        .unwrap_err();
        assert_eq!(error, ConfigError::UnknownEnv("APERTURE_EDGE_PROT".into()));
    }

    #[test]
    fn double_underscore_is_not_a_known_name() {
        let error = load(Sources {
            env: env(&[("APERTURE_DATABASE__URL", "x")]),
            ..Sources::default()
        })
        .unwrap_err();
        assert_eq!(
            error,
            ConfigError::UnknownEnv("APERTURE_DATABASE__URL".into())
        );
    }

    #[test]
    fn unknown_file_key_fails() {
        let file = yaml("edge:\n  port: 9000\n  host: x\n");
        let error = load(Sources {
            file: Some(file.path()),
            ..Sources::default()
        })
        .unwrap_err();
        assert_eq!(error, ConfigError::UnknownFileKey("edge.host".into()));
    }

    #[test]
    fn secret_in_file_fails() {
        let file = yaml("database:\n  url: postgres://db\n");
        let error = load(Sources {
            file: Some(file.path()),
            ..Sources::default()
        })
        .unwrap_err();
        assert_eq!(
            error,
            ConfigError::SecretOutsideEnv {
                key: "database.url".into(),
                source: "the file"
            }
        );
    }

    #[test]
    fn secret_as_flag_fails() {
        let error = load(Sources {
            flags: vec![("database.url", "postgres://db".to_owned())],
            ..Sources::default()
        })
        .unwrap_err();
        assert!(matches!(error, ConfigError::SecretOutsideEnv { .. }));
    }

    #[test]
    fn invalid_value_fails() {
        let error = load(Sources {
            env: env(&[("APERTURE_EDGE_PORT", "eighty")]),
            ..Sources::default()
        })
        .unwrap_err();
        assert!(matches!(error, ConfigError::Invalid(_)));
    }

    #[test]
    fn keys_sharing_an_env_name_are_refused() {
        const CLASH: Schema = Schema {
            keys: &[
                Key::plain("database.pool_size"),
                Key::plain("database.pool.size"),
            ],
            defaults: "",
        };
        assert_eq!(
            CLASH.check(),
            Err(ConfigError::AmbiguousEnvName {
                env: "APERTURE_DATABASE_POOL_SIZE".into(),
                keys: vec!["database.pool_size".into(), "database.pool.size".into()],
            })
        );
    }
}
