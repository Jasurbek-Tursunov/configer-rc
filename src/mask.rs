const MASKED_SHARE: f64 = 0.7;

pub(crate) fn mask(value: &str) -> String {
    let length = value.chars().count();
    let masked = (length as f64 * MASKED_SHARE).round() as usize;
    let start = (length - masked) / 2;

    value
        .chars()
        .enumerate()
        .map(|(index, symbol)| {
            if (start..start + masked).contains(&index) {
                '*'
            } else {
                symbol
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::mask;

    #[test]
    fn hides_middle_of_value() {
        let cases = [
            ("", ""),
            ("a", "*"),
            ("ab", "*b"),
            ("3000", "***0"),
            ("0123456789", "0*******89"),
            ("пароль", "п****ь"),
        ];

        for (value, expected) in cases {
            assert_eq!(mask(value), expected, "value: {value}");
        }
    }
}
