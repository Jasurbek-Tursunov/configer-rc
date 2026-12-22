use std::collections::BTreeMap;
use std::env;
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::duration::parse_duration;
use crate::error::ConfigError;
use crate::loader::{self, Storage, normalize_key};
use crate::mask::mask;
use crate::rules::{Rule, split_list};

const CONFIG_DIR_VARIABLE: &str = "CONFIG_DIR";
const DEFAULT_CONFIG_DIR: &str = "./configs";

pub struct Config {
    storage: Storage,
    defaults: Storage,
}

impl Config {
    pub fn new(allowed_files: &[&str]) -> Result<Self, ConfigError> {
        let dir = env::var_os(CONFIG_DIR_VARIABLE)
            .filter(|dir| !dir.is_empty())
            .map_or_else(|| PathBuf::from(DEFAULT_CONFIG_DIR), PathBuf::from);

        Self::from_dir(dir, allowed_files)
    }

    pub fn from_dir(dir: impl AsRef<Path>, allowed_files: &[&str]) -> Result<Self, ConfigError> {
        Ok(Self {
            storage: loader::load(dir.as_ref(), allowed_files)?,
            defaults: Storage::new(),
        })
    }

    pub fn validate(
        &mut self,
        rules: &[(&str, &str)],
    ) -> Result<BTreeMap<String, Vec<String>>, ConfigError> {
        let mut masked = BTreeMap::new();
        let mut errors = Vec::new();

        for &(key, source) in rules {
            let mut rule = Rule::parse(source).map_err(|message| ConfigError::InvalidRule {
                key: key.to_owned(),
                message,
            })?;
            if let Some(default) = rule.default.take() {
                self.defaults.insert(normalize_key(key), default);
            }

            let values = self.lookup(key);
            errors.extend(rule.check(key, values.as_deref()));
            masked.insert(
                key.to_owned(),
                values.iter().flatten().map(|value| mask(value)).collect(),
            );
        }

        if errors.is_empty() {
            Ok(masked)
        } else {
            Err(ConfigError::Validation(errors))
        }
    }

    pub fn bool(&self, key: &str) -> bool {
        matches!(
            self.string(key).as_str(),
            "1" | "t" | "T" | "true" | "TRUE" | "True"
        )
    }

    pub fn int(&self, key: &str) -> i64 {
        self.string(key).parse().unwrap_or_default()
    }

    pub fn float(&self, key: &str) -> f64 {
        self.string(key).parse().unwrap_or_default()
    }

    pub fn string(&self, key: &str) -> String {
        self.slice(key).into_iter().next().unwrap_or_default()
    }

    pub fn duration(&self, key: &str) -> Duration {
        parse_duration(&self.string(key)).unwrap_or_default()
    }

    pub fn slice(&self, key: &str) -> Vec<String> {
        self.lookup(key).unwrap_or_default()
    }

    fn lookup(&self, key: &str) -> Option<Vec<String>> {
        let key = normalize_key(key);

        process_variable(&key)
            .or_else(|| self.storage.get(&key).cloned())
            .or_else(|| self.defaults.get(&key).cloned())
    }
}

impl fmt::Debug for Config {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Config").finish_non_exhaustive()
    }
}

fn process_variable(key: &str) -> Option<Vec<String>> {
    env::var_os(key)
        .filter(|value| !value.is_empty())
        .map(|value| split_list(&value.to_string_lossy()))
}
