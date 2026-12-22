use std::collections::HashMap;
use std::fs;
use std::path::Path;

use serde_json::Value;
use serde_saphyr::NonFiniteFloatPolicy;

use crate::error::ConfigError;

const SKIPPED_NAME_PART: &str = "example";

pub(crate) type Storage = HashMap<String, Vec<String>>;

#[derive(Clone, Copy)]
enum Format {
    Json,
    Yaml,
    Env,
}

impl Format {
    fn from_file_name(name: &str) -> Option<Self> {
        match name.rsplit_once('.')?.1 {
            "json" => Some(Self::Json),
            "yaml" | "yml" => Some(Self::Yaml),
            "env" => Some(Self::Env),
            _ => None,
        }
    }
}

pub(crate) fn load(dir: &Path, allowed_files: &[&str]) -> Result<Storage, ConfigError> {
    let available = list_files(dir).map_err(|source| ConfigError::ReadDir {
        path: dir.to_path_buf(),
        source,
    })?;
    let selected = select_files(available, allowed_files)?;

    let mut storage = Storage::new();
    for name in selected {
        let Some(format) = Format::from_file_name(&name) else {
            continue;
        };
        let content =
            fs::read_to_string(dir.join(&name)).map_err(|source| ConfigError::ReadFile {
                file: name.clone(),
                source,
            })?;
        parse_into(&content, format, &mut storage).map_err(|message| ConfigError::Parse {
            file: name,
            message,
        })?;
    }

    Ok(storage)
}

pub(crate) fn normalize_key(key: &str) -> String {
    key.replace('.', "_").to_uppercase()
}

fn list_files(dir: &Path) -> std::io::Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            continue;
        }
        if let Ok(name) = entry.file_name().into_string()
            && !name.contains(SKIPPED_NAME_PART)
        {
            names.push(name);
        }
    }
    names.sort_unstable();

    Ok(names)
}

fn select_files(available: Vec<String>, allowed: &[&str]) -> Result<Vec<String>, ConfigError> {
    if allowed.is_empty() {
        return Ok(available);
    }

    allowed
        .iter()
        .map(|&name| {
            if available.iter().any(|file| file == name) {
                Ok(name.to_owned())
            } else {
                Err(ConfigError::AllowedFileNotFound(name.to_owned()))
            }
        })
        .collect()
}

fn parse_into(content: &str, format: Format, storage: &mut Storage) -> Result<(), String> {
    let document = match format {
        Format::Json => serde_json::from_str(content).map_err(|error| error.to_string())?,
        Format::Yaml => parse_yaml(content)?,
        Format::Env => {
            parse_env(content, storage);
            return Ok(());
        }
    };

    match document {
        Value::Null => Ok(()),
        Value::Object(_) => {
            flatten("", document, storage);
            Ok(())
        }
        _ => Err("top level value must be a map".to_owned()),
    }
}

fn parse_yaml(content: &str) -> Result<Value, String> {
    let options = serde_saphyr::options! {
        strict_booleans: true,
        leading_zero_numbers_as_strings: true,
        non_finite_float_policy: NonFiniteFloatPolicy::AsString,
        with_snippet: false,
    };

    serde_saphyr::read_with_options(&mut content.as_bytes(), options)
        .next()
        .unwrap_or(Ok(Value::Null))
        .map_err(|error| error.without_snippet().to_string())
}

fn parse_env(content: &str, storage: &mut Storage) {
    for line in content.lines().map(str::trim) {
        if line.starts_with('#') {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            let values = value.split(',').map(|item| item.trim().to_owned());
            storage.insert(normalize_key(key.trim()), values.collect());
        }
    }
}

fn flatten(prefix: &str, value: Value, storage: &mut Storage) {
    match value {
        Value::Object(fields) => {
            for (key, field) in fields {
                let path = if prefix.is_empty() {
                    key
                } else {
                    format!("{prefix}_{key}")
                };
                flatten(&path, field, storage);
            }
        }
        Value::Array(items) => {
            let mut items = items.into_iter().filter_map(scalar_to_string).peekable();
            if items.peek().is_some() {
                storage
                    .entry(normalize_key(prefix))
                    .or_default()
                    .extend(items);
            }
        }
        scalar => {
            if let Some(text) = scalar_to_string(scalar) {
                storage.insert(normalize_key(prefix), vec![text]);
            }
        }
    }
}

fn scalar_to_string(value: Value) -> Option<String> {
    match value {
        Value::Null => None,
        Value::String(text) => Some(text),
        Value::Number(number) => Some(match number.as_f64() {
            Some(float) if number.is_f64() => float.to_string(),
            _ => number.to_string(),
        }),
        other => Some(other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(content: &str, format: Format) -> Storage {
        let mut storage = Storage::new();
        parse_into(content, format, &mut storage).unwrap();
        storage
    }

    fn assert_values(storage: &Storage, expected: &[(&str, &[&str])]) {
        for (key, values) in expected {
            let actual = storage.get(*key).map(Vec::as_slice).unwrap_or_default();
            assert_eq!(actual, *values, "key: {key}");
        }
        assert_eq!(storage.len(), expected.len(), "{:?}", storage.keys());
    }

    #[test]
    fn flattens_json() {
        let storage = parse(
            r#"{"a": {"b": 1000000, "big": 1e6, "f": 1.5, "n": null, "Max.Size": true},
                "id": 9007199254740993, "list": [1, null, "x", {"k": 1}], "empty": []}"#,
            Format::Json,
        );

        assert_values(
            &storage,
            &[
                ("A_B", &["1000000"]),
                ("A_BIG", &["1000000"]),
                ("A_F", &["1.5"]),
                ("A_MAX_SIZE", &["true"]),
                ("ID", &["9007199254740993"]),
                ("LIST", &["1", "x", r#"{"k":1}"#]),
            ],
        );
    }

    #[test]
    fn flattens_yaml() {
        let storage = parse(
            "base: &base\n  port: 80\nweb:\n  <<: *base\n  on: yes\n  debug: true\n  ttl: 5s\n  \
             code: 007\n  nan: .nan\n  none: ~\n  hosts:\n    - a\n    - b\n",
            Format::Yaml,
        );

        assert_values(
            &storage,
            &[
                ("BASE_PORT", &["80"]),
                ("WEB_PORT", &["80"]),
                ("WEB_ON", &["yes"]),
                ("WEB_DEBUG", &["true"]),
                ("WEB_TTL", &["5s"]),
                ("WEB_CODE", &["007"]),
                ("WEB_NAN", &[".nan"]),
                ("WEB_HOSTS", &["a", "b"]),
            ],
        );
    }

    #[test]
    fn reads_first_yaml_document() {
        for content in ["k: 1\n---\n", "---\nk: 1\n---\nk: 2\n", "k: 1\n...\n"] {
            assert_values(&parse(content, Format::Yaml), &[("K", &["1"])]);
        }
    }

    #[test]
    fn parses_env() {
        let storage = parse(
            "# note\n\nDSN = postgres://h/db?a=b \nlist=a, b\nservice.name=x\nEMPTY=\nbroken\n",
            Format::Env,
        );

        assert_values(
            &storage,
            &[
                ("DSN", &["postgres://h/db?a=b"]),
                ("LIST", &["a", "b"]),
                ("SERVICE_NAME", &["x"]),
                ("EMPTY", &[""]),
            ],
        );
    }

    #[test]
    fn accepts_documents_without_values() {
        let cases = [
            ("null", Format::Json),
            ("{}", Format::Json),
            ("", Format::Yaml),
            ("# only a comment\n", Format::Yaml),
            ("---\n", Format::Yaml),
            ("", Format::Env),
        ];

        for (content, format) in cases {
            assert!(parse(content, format).is_empty(), "content: {content:?}");
        }
    }

    #[test]
    fn rejects_non_map_documents() {
        for (content, format) in [("[1]", Format::Json), ("- 1", Format::Yaml)] {
            let result = parse_into(content, format, &mut Storage::new());

            assert!(result.is_err(), "content: {content}");
        }
    }
}
