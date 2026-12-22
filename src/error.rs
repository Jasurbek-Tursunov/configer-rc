use std::io;
use std::path::PathBuf;

use thiserror::Error;

#[derive(Debug, Error)]
#[non_exhaustive]
pub enum ConfigError {
    #[error("failed to read config directory '{}': {source}", path.display())]
    ReadDir { path: PathBuf, source: io::Error },

    #[error("allowed file not found: {0}")]
    AllowedFileNotFound(String),

    #[error("failed to read config file '{file}': {source}")]
    ReadFile { file: String, source: io::Error },

    #[error("failed to parse config file '{file}': {message}")]
    Parse { file: String, message: String },

    #[error("invalid rule for key '{key}': {message}")]
    InvalidRule { key: String, message: String },

    #[error("{}", join_errors(.0))]
    Validation(Vec<FieldError>),
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("Key: '{key}' Error:Field validation for '{key}' failed on the '{rule}' tag")]
#[non_exhaustive]
pub struct FieldError {
    pub key: String,
    pub rule: String,
}

fn join_errors(errors: &[FieldError]) -> String {
    errors
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n")
}
