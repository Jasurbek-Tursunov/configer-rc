use std::fs;
use std::time::Duration;

use configer_rc::{Config, ConfigError};
use tempfile::TempDir;

fn config_dir(files: &[(&str, &str)]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (name, content) in files {
        fs::write(dir.path().join(name), content).unwrap();
    }
    dir
}

fn load(files: &[(&str, &str)]) -> Config {
    Config::from_dir(config_dir(files).path(), &[]).unwrap()
}

#[test]
fn reads_typed_values() {
    let config = load(&[(
        "app.yaml",
        "crc:\n  on: true\n  port: 8080\n  ratio: 0.25\n  name: svc\n  ttl: 1h30m\n  hosts: [a, b]\n",
    )]);

    assert!(config.bool("crc.on"));
    assert_eq!(config.int("crc.port"), 8080);
    assert_eq!(config.float("crc.ratio"), 0.25);
    assert_eq!(config.string("CRC_NAME"), "svc");
    assert_eq!(config.duration("crc.ttl"), Duration::from_secs(5_400));
    assert_eq!(config.slice("crc.hosts"), ["a", "b"]);
    assert_eq!(config.string("crc.hosts"), "a");
}

#[test]
fn returns_zero_values_for_missing_and_malformed_keys() {
    let config = load(&[("app.env", "CRC_BAD=oops")]);

    for key in ["crc.bad", "crc.missing"] {
        assert!(!config.bool(key));
        assert_eq!(config.int(key), 0);
        assert_eq!(config.float(key), 0.0);
        assert_eq!(config.duration(key), Duration::ZERO);
    }
    assert_eq!(config.string("crc.missing"), "");
    assert!(config.slice("crc.missing").is_empty());
}

#[test]
fn later_files_override_scalars_and_extend_lists() {
    let config = load(&[
        ("b.yaml", "crc_name: second\ncrc_list: [b]\n"),
        ("a.json", r#"{"crc_name": "first", "crc_list": ["a"]}"#),
    ]);

    assert_eq!(config.string("crc.name"), "second");
    assert_eq!(config.slice("crc.list"), ["a", "b"]);
}

#[test]
fn reads_only_allowed_files_in_given_order() {
    let dir = config_dir(&[
        ("a.env", "CRC_X=a"),
        ("b.env", "CRC_X=b"),
        ("c.env", "CRC_X=c"),
    ]);

    let config = Config::from_dir(dir.path(), &["b.env", "a.env"]).unwrap();

    assert_eq!(config.string("crc.x"), "a");
}

#[test]
fn reads_dot_env_and_skips_unrelated_entries() {
    let dir = config_dir(&[
        (".env", "CRC_X=dot"),
        ("example.env", "CRC_X=example"),
        ("notes.txt", "CRC_X=txt"),
    ]);
    fs::create_dir(dir.path().join("nested.env")).unwrap();

    let config = Config::from_dir(dir.path(), &[]).unwrap();

    assert_eq!(config.string("crc.x"), "dot");
}

#[cfg(unix)]
#[test]
fn skips_directory_symlink_without_known_extension() {
    let dir = config_dir(&[("app.env", "CRC_X=1")]);
    let target = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(target.path(), dir.path().join("..data")).unwrap();

    let config = Config::from_dir(dir.path(), &[]).unwrap();

    assert_eq!(config.int("crc.x"), 1);
}

#[test]
fn reports_loading_errors() {
    let dir = config_dir(&[
        ("bad.json", "{"),
        ("bad.yaml", "a: [1"),
        ("x.example.env", "A=1"),
    ]);

    let missing_dir = Config::from_dir(dir.path().join("none"), &[]).unwrap_err();
    let missing_file = Config::from_dir(dir.path(), &["none.env"]).unwrap_err();
    let example_file = Config::from_dir(dir.path(), &["x.example.env"]).unwrap_err();
    let bad_json = Config::from_dir(dir.path(), &["bad.json"]).unwrap_err();
    let bad_yaml = Config::from_dir(dir.path(), &["bad.yaml"]).unwrap_err();

    assert!(matches!(missing_dir, ConfigError::ReadDir { .. }));
    assert!(matches!(missing_file, ConfigError::AllowedFileNotFound(name) if name == "none.env"));
    assert!(matches!(example_file, ConfigError::AllowedFileNotFound(_)));
    assert!(matches!(bad_json, ConfigError::Parse { file, .. } if file == "bad.json"));
    assert!(matches!(bad_yaml, ConfigError::Parse { file, .. } if file == "bad.yaml"));
}

#[test]
fn does_not_leak_values_in_errors_or_debug() {
    let secret = "s3cr3t-value";
    let yaml = format!("password: {secret}\nlist: [1\nother: {secret}\n");
    let dir = config_dir(&[
        ("bad.yaml", &yaml),
        ("ok.env", &format!("CRC_URL={secret}")),
    ]);

    let parse_error = Config::from_dir(dir.path(), &["bad.yaml"]).unwrap_err();
    let mut config = Config::from_dir(dir.path(), &["ok.env"]).unwrap();
    let validation_error = config.validate(&[("crc.url", "dive,url")]).unwrap_err();

    for text in [
        format!("{parse_error} {parse_error:?}"),
        format!("{validation_error} {validation_error:?}"),
        format!("{config:?}"),
    ] {
        assert!(!text.contains(secret), "{text}");
    }
}

#[test]
fn validates_and_returns_masked_values() {
    let mut config = load(&[("app.env", "CRC_TOKEN=0123456789")]);

    let masked = config
        .validate(&[
            ("crc.token", "validate:required,dive"),
            ("crc.port", "validate:required,dive,numeric; default:3000"),
            ("crc.optional", "validate:omitempty,dive,url"),
        ])
        .unwrap();

    assert_eq!(masked["crc.token"], ["0*******89"]);
    assert_eq!(masked["crc.port"], ["***0"]);
    assert!(masked["crc.optional"].is_empty());
    assert_eq!(config.int("crc.port"), 3000);
}

#[test]
fn collects_all_validation_errors() {
    let mut config = load(&[("app.env", "CRC_URLS=http://a.b,nope")]);

    let error = config
        .validate(&[("crc.dsn", "required"), ("crc.urls", "required,dive,url")])
        .unwrap_err();

    assert_eq!(
        error.to_string(),
        "Key: 'crc.dsn' Error:Field validation for 'crc.dsn' failed on the 'required' tag\n\
         Key: 'crc.urls[1]' Error:Field validation for 'crc.urls[1]' failed on the 'url' tag"
    );
}

#[test]
fn rejects_unknown_rule() {
    let error = load(&[]).validate(&[("crc.x", "requierd")]).unwrap_err();

    assert!(matches!(error, ConfigError::InvalidRule { key, .. } if key == "crc.x"));
}
