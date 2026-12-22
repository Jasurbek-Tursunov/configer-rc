use std::env;
use std::fs;

use configer_rc::Config;

#[test]
fn process_environment_has_highest_priority() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a.json"), r#"{"crc": {"json": "file"}}"#).unwrap();
    fs::write(
        dir.path().join("b.yaml"),
        "crc:\n  yaml: file\n  blank: file\n",
    )
    .unwrap();
    fs::write(dir.path().join(".env"), "CRC_DOTENV=file\n").unwrap();
    unsafe {
        env::set_var("CONFIG_DIR", dir.path());
        env::set_var("CRC_JSON", "process");
        env::set_var("CRC_YAML", "a,b");
        env::set_var("CRC_DOTENV", "process");
        env::set_var("CRC_DEFAULT", "42");
        env::set_var("CRC_BLANK", "");
        env::set_var("CRC_INVALID", "text");
    }

    let mut config = Config::new(&[]).unwrap();
    config
        .validate(&[
            ("crc.default", "required,dive,numeric; default:1"),
            ("crc.fallback", "required; default:2"),
        ])
        .unwrap();
    let invalid = config.validate(&[("crc.invalid", "dive,numeric; default:3")]);

    assert_eq!(config.string("crc.json"), "process");
    assert_eq!(config.slice("crc.yaml"), ["a", "b"]);
    assert_eq!(config.string("crc.dotenv"), "process");
    assert_eq!(config.int("crc.default"), 42);
    assert_eq!(config.int("crc.fallback"), 2);
    assert_eq!(config.string("crc.blank"), "file");
    assert!(invalid.is_err());

    unsafe { env::set_var("CRC_JSON", "changed") };
    assert_eq!(config.string("crc.json"), "changed");
}
