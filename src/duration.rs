use std::time::Duration;

const MAX_FRACTION_DIGITS: usize = 18;

pub(crate) fn parse_duration(value: &str) -> Option<Duration> {
    let mut rest = value.strip_prefix('+').unwrap_or(value);
    if rest == "0" {
        return Some(Duration::ZERO);
    }
    if rest.is_empty() {
        return None;
    }

    let mut total: u128 = 0;
    while !rest.is_empty() {
        let (nanos, tail) = parse_segment(rest)?;
        total = total.checked_add(nanos)?;
        rest = tail;
    }

    i64::try_from(total)
        .ok()
        .map(|nanos| Duration::from_nanos(nanos.unsigned_abs()))
}

fn parse_segment(input: &str) -> Option<(u128, &str)> {
    let (whole, rest) = split_digits(input);
    let (fraction, rest) = match rest.strip_prefix('.') {
        Some(tail) => split_digits(tail),
        None => ("", rest),
    };
    if whole.is_empty() && fraction.is_empty() {
        return None;
    }

    let unit_end = rest
        .find(|symbol: char| symbol == '.' || symbol.is_ascii_digit())
        .unwrap_or(rest.len());
    let (unit, tail) = rest.split_at(unit_end);
    let unit = unit_nanos(unit)?;

    let whole = parse_digits(whole)?.checked_mul(unit)?;
    let fraction = &fraction[..fraction.len().min(MAX_FRACTION_DIGITS)];
    let scale = 10u128.pow(fraction.len() as u32);
    let fraction = parse_digits(fraction)? * unit / scale;

    Some((whole.checked_add(fraction)?, tail))
}

fn split_digits(input: &str) -> (&str, &str) {
    let end = input
        .find(|symbol: char| !symbol.is_ascii_digit())
        .unwrap_or(input.len());
    input.split_at(end)
}

fn parse_digits(digits: &str) -> Option<u128> {
    if digits.is_empty() {
        return Some(0);
    }
    digits.parse().ok()
}

fn unit_nanos(unit: &str) -> Option<u128> {
    match unit {
        "ns" => Some(1),
        "us" | "µs" | "μs" => Some(1_000),
        "ms" => Some(1_000_000),
        "s" => Some(1_000_000_000),
        "m" => Some(60 * 1_000_000_000),
        "h" => Some(3_600 * 1_000_000_000),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_durations() {
        let cases = [
            ("0", Duration::ZERO),
            ("5s", Duration::from_secs(5)),
            ("+5s", Duration::from_secs(5)),
            ("1h30m", Duration::from_secs(5_400)),
            ("1.5s", Duration::from_millis(1_500)),
            (".5h", Duration::from_secs(1_800)),
            ("2.s", Duration::from_secs(2)),
            ("300ms", Duration::from_millis(300)),
            ("10us", Duration::from_micros(10)),
            ("10µs", Duration::from_micros(10)),
            ("7ns", Duration::from_nanos(7)),
            (
                "0.1234567890123456789012s",
                Duration::from_nanos(123_456_789),
            ),
        ];

        for (value, expected) in cases {
            assert_eq!(parse_duration(value), Some(expected), "value: {value}");
        }
    }

    #[test]
    fn rejects_invalid_durations() {
        let cases = [
            "",
            "+",
            "5",
            "s",
            ".s",
            "5 s",
            "-5s",
            "5d",
            "1h30",
            "9999999h",
            "99999999999999999999999999999999999999999h",
        ];

        for value in cases {
            assert_eq!(parse_duration(value), None, "value: {value}");
        }
    }
}
