# configer-rc

Layered application configuration for Rust. It reads JSON, YAML and `.env` files
from a directory, lets the process environment override them, validates values with
short string rules and returns masked values that are safer to log.

## Usage

```sh
cargo add configer-rc
```

```rust,no_run
use configer_rc::{Config, ConfigError};

const RULES: &[(&str, &str)] = &[
    ("controller.http.port", "validate:required,dive,numeric; default:3000"),
    ("controller.http.read_timeout", "validate:required,dive; default:5s"),
    ("repository.postgres.dsn", "validate:required,dive,url"),
];

fn main() -> Result<(), ConfigError> {
    let mut config = Config::new(&[])?;
    let masked = config.validate(RULES)?;
    println!("service configured: {masked:?}");

    let port = config.int("controller.http.port");
    let timeout = config.duration("controller.http.read_timeout");
    println!("listening on {port}, read timeout {timeout:?}");

    Ok(())
}
```

`Config::new` reads the directory from the `CONFIG_DIR` variable, or `./configs` when
it is not set. `Config::from_dir` takes the directory explicitly. Both accept a list of
file names to load; an empty list loads every supported file.

## Priority

1. Process environment variables. An empty variable counts as not set.
2. Files from the config directory.
3. `default:` values from the rules, available after `validate`.

The environment is read on every access.

## Keys

Nested keys are joined with `_` and upper-cased, so `controller.http.port`,
`CONTROLLER_HTTP_PORT` and the YAML below all refer to the same value:

```yaml
controller:
  http:
    port: 8080
```

## Files

- Supported extensions: `.json`, `.yaml`, `.yml`, `.env`. Other files are ignored.
- Directories and files with `example` in the name are skipped.
- Files are read in name order, or in the order of the given list. A later value
  replaces an earlier one, except JSON and YAML lists, which are appended to it.
- Only the first document of a YAML file is used.
- `null` means that the value is not set.
- `.env` files contain `KEY=value` lines and `#` comment lines. Commas separate list
  items. Quotes are kept as part of the value.

## Getters

| Method | Type | Notes |
|---|---|---|
| `bool` | `bool` | `1`, `t`, `T`, `true`, `TRUE`, `True` are true |
| `int` | `i64` | |
| `float` | `f64` | |
| `string` | `String` | first item of a list |
| `duration` | `Duration` | `300ms`, `1.5s`, `1h30m`; units `ns`, `us`, `ms`, `s`, `m`, `h` |
| `slice` | `Vec<String>` | all items |

Getters return a zero value when the key is missing or cannot be parsed. Use `validate`
at startup to catch such problems early.

## Rules

A rule looks like `validate:<checks>; default:<value>`. Both parts are optional, and the
`validate:` prefix may be omitted. Every value is a list, so checks before `dive` apply to
the whole list and checks after it apply to each item.

| Check | Before `dive` | After `dive` |
|---|---|---|
| `required` | the key is set | the item is not empty |
| `omitempty` | skip other checks when the key is not set | skip other checks for an empty item |
| `min=N`, `max=N` | number of items | number of characters |
| `url`, `email`, `numeric`, `base64` | not allowed | format of the item |
| `oneof=a b 'c d'` | not allowed | the item is one of the options |

`KEY=` in a file sets the key to an empty item, so use `required,dive,required` to reject
it. An unknown check returns `ConfigError::InvalidRule`. Failed checks are collected into
`ConfigError::Validation`, which never contains the values themselves.

## Masking

`validate` returns every value from the rules with about 70% of its characters replaced by
`*`. Characters at the edges may stay visible, so treat the result as a log hint and not
as encryption.

## License

MIT
