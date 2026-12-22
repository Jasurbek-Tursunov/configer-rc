use url::Url;
use validator::ValidateEmail;

use crate::error::FieldError;

const SECTION_SEPARATOR: char = ';';
const CHECK_SEPARATOR: char = ',';
const VALIDATE_PREFIX: &str = "validate:";
const DEFAULT_PREFIX: &str = "default:";
const DIVE: &str = "dive";

#[derive(Debug, PartialEq)]
enum Check {
    Required,
    OmitEmpty,
    Url,
    OneOf(Vec<String>),
    Numeric,
    Min(usize),
    Max(usize),
    Email,
    Base64,
}

#[derive(Debug, Default)]
pub(crate) struct Rule {
    pub(crate) default: Option<Vec<String>>,
    list_checks: Vec<Check>,
    item_checks: Vec<Check>,
}

impl Rule {
    pub(crate) fn parse(source: &str) -> Result<Self, String> {
        let mut checks = "";
        let mut default = None;

        for section in source.split(SECTION_SEPARATOR).map(str::trim) {
            if let Some(value) = section.strip_prefix(DEFAULT_PREFIX) {
                default = (!value.is_empty()).then(|| split_list(value));
            } else if !section.is_empty() {
                checks = section.strip_prefix(VALIDATE_PREFIX).unwrap_or(section);
            }
        }

        let (list_checks, item_checks) = parse_checks(checks)?;

        Ok(Self {
            default,
            list_checks,
            item_checks,
        })
    }

    pub(crate) fn check(&self, key: &str, values: Option<&[String]>) -> Vec<FieldError> {
        for check in &self.list_checks {
            if *check == Check::OmitEmpty && values.is_none() {
                return Vec::new();
            }
            if !check.accepts_list(values) {
                return vec![check.error(key.to_owned())];
            }
        }

        values
            .unwrap_or_default()
            .iter()
            .enumerate()
            .filter_map(|(index, value)| {
                self.failed_item_check(value)
                    .map(|check| check.error(format!("{key}[{index}]")))
            })
            .collect()
    }

    fn failed_item_check(&self, value: &str) -> Option<&Check> {
        for check in &self.item_checks {
            if *check == Check::OmitEmpty && value.is_empty() {
                return None;
            }
            if !check.accepts_item(value) {
                return Some(check);
            }
        }

        None
    }
}

impl Check {
    fn parse(source: &str) -> Result<Self, String> {
        let (name, param) = match source.split_once('=') {
            Some((name, param)) => (name, Some(param)),
            None => (source, None),
        };

        match (name, param) {
            ("required", None) => Ok(Self::Required),
            ("omitempty", None) => Ok(Self::OmitEmpty),
            ("url", None) => Ok(Self::Url),
            ("numeric", None) => Ok(Self::Numeric),
            ("email", None) => Ok(Self::Email),
            ("base64", None) => Ok(Self::Base64),
            ("oneof", Some(param)) => parse_options(param).map(Self::OneOf),
            ("min", Some(param)) => parse_length(param).map(Self::Min),
            ("max", Some(param)) => parse_length(param).map(Self::Max),
            _ => Err(format!("unsupported check '{source}'")),
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Self::Required => "required",
            Self::OmitEmpty => "omitempty",
            Self::Url => "url",
            Self::OneOf(_) => "oneof",
            Self::Numeric => "numeric",
            Self::Min(_) => "min",
            Self::Max(_) => "max",
            Self::Email => "email",
            Self::Base64 => "base64",
        }
    }

    fn applies_to_list(&self) -> bool {
        matches!(
            self,
            Self::Required | Self::OmitEmpty | Self::Min(_) | Self::Max(_)
        )
    }

    fn accepts_list(&self, values: Option<&[String]>) -> bool {
        let length = values.map_or(0, <[String]>::len);

        match self {
            Self::Required => values.is_some(),
            Self::Min(min) => length >= *min,
            Self::Max(max) => length <= *max,
            _ => true,
        }
    }

    fn accepts_item(&self, value: &str) -> bool {
        match self {
            Self::Required => !value.is_empty(),
            Self::OmitEmpty => true,
            Self::Url => is_url(value),
            Self::OneOf(options) => options.iter().any(|option| option == value),
            Self::Numeric => is_numeric(value),
            Self::Min(min) => value.chars().count() >= *min,
            Self::Max(max) => value.chars().count() <= *max,
            Self::Email => is_email(value),
            Self::Base64 => is_base64(value),
        }
    }

    fn error(&self, key: String) -> FieldError {
        FieldError {
            key,
            rule: self.name().to_owned(),
        }
    }
}

pub(crate) fn split_list(value: &str) -> Vec<String> {
    value.split(',').map(str::to_owned).collect()
}

fn parse_checks(source: &str) -> Result<(Vec<Check>, Vec<Check>), String> {
    let mut list_checks = Vec::new();
    let mut item_checks = Vec::new();
    if source.trim().is_empty() {
        return Ok((list_checks, item_checks));
    }

    let mut inside_items = false;
    for name in source.split(CHECK_SEPARATOR).map(str::trim) {
        if name == DIVE {
            if inside_items {
                return Err("'dive' can be used only once".to_owned());
            }
            inside_items = true;
            continue;
        }

        let check = Check::parse(name)?;
        if inside_items {
            item_checks.push(check);
        } else if check.applies_to_list() {
            list_checks.push(check);
        } else {
            return Err(format!("check '{name}' must follow 'dive'"));
        }
    }

    Ok((list_checks, item_checks))
}

fn parse_length(param: &str) -> Result<usize, String> {
    param
        .parse()
        .map_err(|_| format!("'{param}' is not a valid length"))
}

fn parse_options(param: &str) -> Result<Vec<String>, String> {
    let mut options = Vec::new();
    let mut rest = param.trim_start();

    while !rest.is_empty() {
        let (option, tail) = match rest.strip_prefix('\'') {
            Some(quoted) => quoted
                .split_once('\'')
                .ok_or_else(|| "unclosed quote in 'oneof'".to_owned())?,
            None => rest.split_once(char::is_whitespace).unwrap_or((rest, "")),
        };
        options.push(option.to_owned());
        rest = tail.trim_start();
    }

    if options.is_empty() {
        return Err("'oneof' requires at least one option".to_owned());
    }

    Ok(options)
}

fn is_url(value: &str) -> bool {
    if value.trim() != value {
        return false;
    }
    let (Ok(url), Some((_, rest))) = (Url::parse(value), value.split_once(':')) else {
        return false;
    };
    let has_target = match rest.strip_prefix("//") {
        _ if url.scheme() == "file" => rest.starts_with('/') && !matches!(url.path(), "" | "/"),
        Some(authority) => !authority.is_empty() && !authority.starts_with(['/', '?', '#']),
        None => !rest.is_empty() && !rest.starts_with(['/', '?', '#']),
    };

    has_target || url.fragment().is_some_and(|fragment| !fragment.is_empty())
}

fn is_email(value: &str) -> bool {
    let has_top_level_domain = value
        .rsplit_once('@')
        .and_then(|(_, domain)| domain.rsplit_once('.'))
        .is_some_and(|(_, label)| label.starts_with(char::is_alphabetic));

    has_top_level_domain && value.validate_email()
}

fn is_numeric(value: &str) -> bool {
    let unsigned = value.strip_prefix(['+', '-']).unwrap_or(value);
    let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, "0"));

    [whole, fraction]
        .iter()
        .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
}

fn is_base64(value: &str) -> bool {
    let unpadded = value.trim_end_matches('=');
    let padding = value.len() - unpadded.len();

    !unpadded.is_empty()
        && value.len().is_multiple_of(4)
        && padding <= 2
        && unpadded
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/'))
}

#[cfg(test)]
mod tests {
    use super::*;

    type ListCase<'a> = (&'a str, Option<&'a [&'a str]>, Option<&'a str>);

    fn failures(rule: &str, values: Option<&[&str]>) -> Vec<(String, String)> {
        let values: Option<Vec<String>> =
            values.map(|items| items.iter().map(ToString::to_string).collect());

        Rule::parse(rule)
            .unwrap()
            .check("K", values.as_deref())
            .into_iter()
            .map(|error| (error.key, error.rule))
            .collect()
    }

    #[test]
    fn checks_list_before_dive() {
        let cases: [ListCase; 11] = [
            ("required", None, Some("required")),
            ("required", Some(&[""]), None),
            ("validate:required", Some(&["a"]), None),
            ("omitempty,min=2", None, None),
            ("omitempty,min=2", Some(&["a"]), Some("min")),
            ("min=1", None, Some("min")),
            ("max=1", Some(&["a", "b"]), Some("max")),
            ("max=2", Some(&["a", "b"]), None),
            ("required,dive,url", None, Some("required")),
            ("dive,url", None, None),
            ("", None, None),
        ];

        for (rule, values, expected) in cases {
            let expected: Vec<_> = expected
                .map(|name| ("K".to_owned(), name.to_owned()))
                .into_iter()
                .collect();
            assert_eq!(failures(rule, values), expected, "{rule} {values:?}");
        }
    }

    #[test]
    fn checks_items_after_dive() {
        let cases: [(&str, &[&str], &[&str]); 9] = [
            ("required", &["a"], &[""]),
            ("omitempty,url", &["", "http://a.b"], &["x"]),
            (
                "url",
                &[
                    "http://a.b",
                    "postgres://u:p@h:5432/db",
                    "nats://localhost:4222",
                    "file:///etc/x",
                    "mailto:a@b.c",
                ],
                &[
                    "",
                    "a.b",
                    "/path",
                    "http://",
                    "nats://",
                    "file:///",
                    "http:///x",
                    "http:/x",
                    " http://a.b ",
                    "file:x",
                ],
            ),
            (
                "oneof=api 'two words'",
                &["api", "two words"],
                &["", "two", "API"],
            ),
            (
                "numeric",
                &["0", "-1", "+1.5", "007"],
                &["", "-", "1.", ".5", "1e3", "a"],
            ),
            ("min=2", &["ab", "яя"], &["", "5"]),
            ("max=2", &["", "ab", "яя"], &["100"]),
            (
                "email",
                &["a@b.com"],
                &["", "a", "a@", "@b.com", "a@b", "a@127.0.0.1"],
            ),
            (
                "base64",
                &["YQ==", "YWI=", "YWJj"],
                &["", "YQ", "Y===", "====", "Y Q=", "Y=Q="],
            ),
        ];

        for (checks, valid, invalid) in cases {
            let rule = format!("validate:required,dive,{checks}");
            for value in valid {
                assert_eq!(failures(&rule, Some(&[value])), [], "{rule}: '{value}'");
            }
            for value in invalid {
                assert_eq!(
                    failures(&rule, Some(&[value])).len(),
                    1,
                    "{rule}: '{value}'"
                );
            }
        }
    }

    #[test]
    fn reports_index_of_each_invalid_item() {
        let actual = failures("dive,required,numeric", Some(&["1", "x", ""]));

        let expected = [("K[1]", "numeric"), ("K[2]", "required")]
            .map(|(key, rule)| (key.to_owned(), rule.to_owned()));
        assert_eq!(actual, expected);
    }

    #[test]
    fn parses_default_in_any_position() {
        let cases = [
            ("default:3000", Some(vec!["3000"])),
            ("validate:required,dive;default:a,b", Some(vec!["a", "b"])),
            (
                "default:http://a:1/; validate:required",
                Some(vec!["http://a:1/"]),
            ),
            ("validate:required; default:", None),
            ("required", None),
        ];

        for (source, expected) in cases {
            let expected: Option<Vec<String>> =
                expected.map(|items| items.into_iter().map(str::to_owned).collect());
            assert_eq!(Rule::parse(source).unwrap().default, expected, "{source}");
        }
    }

    #[test]
    fn rejects_invalid_rules() {
        let cases = [
            "requierd",
            "required,",
            "required=1",
            "url",
            "numeric,dive",
            "dive,dive",
            "dive,min",
            "dive,min=x",
            "dive,oneof=",
            "dive,oneof='a",
            "dive,url|email",
        ];

        for source in cases {
            assert!(Rule::parse(source).is_err(), "{source}");
        }
    }
}
