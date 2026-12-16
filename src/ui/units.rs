//! Figures as short text for narrow columns.

/// Bytes in binary units, with one decimal below 100: `0B`, `1.5K`, `150M`, `31.4G`.
pub fn bytes(value: u64) -> String {
    const UNITS: [&str; 5] = ["B", "K", "M", "G", "T"];
    let mut amount = value as f64;
    let mut unit = 0;
    while amount >= 1024.0 && unit < UNITS.len() - 1 {
        amount /= 1024.0;
        unit += 1;
    }
    if unit == 0 || amount >= 100.0 {
        format!("{amount:.0}{}", UNITS[unit])
    } else {
        format!("{amount:.1}{}", UNITS[unit])
    }
}

/// Seconds as the two largest units: `12s`, `4m 5s`, `3h 12m`, `2d 16h`.
pub fn span(seconds: u64) -> String {
    let (days, hours) = (seconds / 86_400, seconds % 86_400 / 3_600);
    let (minutes, rest) = (seconds % 3_600 / 60, seconds % 60);
    if days > 0 {
        format!("{days}d {hours}h")
    } else if hours > 0 {
        format!("{hours}h {minutes}m")
    } else if minutes > 0 {
        format!("{minutes}m {rest}s")
    } else {
        format!("{rest}s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_span_gives_the_two_largest_units() {
        assert_eq!(span(12), "12s");
        assert_eq!(span(245), "4m 5s");
        assert_eq!(span(3 * 3_600 + 12 * 60 + 7), "3h 12m");
        assert_eq!(span(2 * 86_400 + 16 * 3_600 + 59), "2d 16h");
    }

    #[test]
    fn bytes_use_the_largest_unit_with_one_decimal_below_100() {
        assert_eq!(bytes(0), "0B");
        assert_eq!(bytes(1023), "1023B");
        assert_eq!(bytes(1536), "1.5K");
        assert_eq!(bytes(150 << 20), "150M");
        assert_eq!(bytes(33_744_814_080), "31.4G");
        assert_eq!(bytes(3 << 40), "3.0T");
    }
}
