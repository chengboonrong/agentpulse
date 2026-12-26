//! Native macOS Foundation formatters for numbers, USD currency, percentages,
//! and localized dates/times. Every function takes an explicit BCP 47 locale
//! identifier (e.g. `"en"`, `"zh-Hans"`, `"ja"`, `"ms"`) so app overrides and
//! tests stay deterministic.

use std::cell::RefCell;
use std::collections::HashMap;

use objc2::rc::{Retained, autoreleasepool};
use objc2_foundation::{
    NSDate, NSDateFormatter, NSDateFormatterStyle, NSLocale, NSNumber, NSNumberFormatter,
    NSNumberFormatterRoundingMode, NSNumberFormatterStyle, NSString, NSTimeZone, ns_string,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct NumberKey {
    locale: String,
    kind: u8,
    min_fraction: usize,
    max_fraction: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum DateKind {
    Template(String),
    MediumDate,
}

thread_local! {
    static NUMBER_CACHE: RefCell<HashMap<NumberKey, Retained<NSNumberFormatter>>> =
        RefCell::new(HashMap::new());
    static DATE_CACHE: RefCell<HashMap<(String, DateKind), Retained<NSDateFormatter>>> =
        RefCell::new(HashMap::new());
}

fn clean_zero(value: f64) -> f64 {
    if value == 0.0 { 0.0 } else { value }
}

fn format_with_number(
    value: f64,
    locale: &str,
    kind: u8,
    min_fraction: usize,
    max_fraction: usize,
    fallback: impl FnOnce(f64) -> String,
) -> String {
    let value = clean_zero(value);
    if !value.is_finite() {
        return fallback(value);
    }
    autoreleasepool(|_| {
        let key = NumberKey {
            locale: locale.to_owned(),
            kind,
            min_fraction,
            max_fraction,
        };
        NUMBER_CACHE.with(|cache| {
            let mut cache = cache.borrow_mut();
            let formatter = cache.entry(key).or_insert_with(|| {
                let f = NSNumberFormatter::new();
                let ns_locale = NSLocale::localeWithLocaleIdentifier(&NSString::from_str(locale));
                f.setLocale(Some(&ns_locale));
                match kind {
                    0 => f.setNumberStyle(NSNumberFormatterStyle::DecimalStyle),
                    1 => {
                        f.setNumberStyle(NSNumberFormatterStyle::CurrencyStyle);
                        f.setCurrencyCode(Some(ns_string!("USD")));
                        // Half-up keeps $0.005 aligned with the <$0.01 cutoff instead of rounding to $0.00.
                        f.setRoundingMode(NSNumberFormatterRoundingMode::RoundHalfUp);
                    }
                    _ => f.setNumberStyle(NSNumberFormatterStyle::PercentStyle),
                }
                f.setMinimumFractionDigits(min_fraction);
                f.setMaximumFractionDigits(max_fraction);
                f
            });
            let number = NSNumber::numberWithDouble(value);
            formatter
                .stringFromNumber(&number)
                .map(|s| s.to_string())
                .unwrap_or_else(|| fallback(value))
        })
    })
}

/// Locale-formatted decimal number with grouping separators.
pub fn format_decimal(
    value: f64,
    locale: &str,
    min_fraction: usize,
    max_fraction: usize,
) -> String {
    format_with_number(value, locale, 0, min_fraction, max_fraction, |v| {
        format!("{v:.max_fraction$}")
    })
}

/// Locale-formatted USD currency (e.g. `"$55.55"`, `"US$55.55"`, `"USD55.55"`).
pub fn format_usd(amount: f64, locale: &str, min_fraction: usize, max_fraction: usize) -> String {
    format_with_number(amount, locale, 1, min_fraction, max_fraction, |v| {
        format!("${v:.max_fraction$}")
    })
}

/// Locale-formatted percentage where `percent` is on the 0..=100 scale (e.g. `62.0` -> `"62%"`).
pub fn format_percent(percent: f64, locale: &str, decimals: usize) -> String {
    format_with_number(percent / 100.0, locale, 2, decimals, decimals, |v| {
        format!("{:.decimals$}%", v * 100.0)
    })
}

fn format_date(
    unix_secs: f64,
    tz_offset_secs: Option<i32>,
    locale: &str,
    kind: DateKind,
) -> String {
    autoreleasepool(|_| {
        DATE_CACHE.with(|cache| {
            let mut cache = cache.borrow_mut();
            let formatter = cache
                .entry((locale.to_owned(), kind.clone()))
                .or_insert_with(|| {
                    let f = NSDateFormatter::new();
                    let ns_locale =
                        NSLocale::localeWithLocaleIdentifier(&NSString::from_str(locale));
                    f.setLocale(Some(&ns_locale));
                    match &kind {
                        DateKind::Template(template) => {
                            f.setLocalizedDateFormatFromTemplate(&NSString::from_str(template));
                        }
                        DateKind::MediumDate => {
                            f.setDateStyle(NSDateFormatterStyle::MediumStyle);
                            f.setTimeStyle(NSDateFormatterStyle::NoStyle);
                        }
                    }
                    f
                });
            let tz = match tz_offset_secs {
                Some(offset) => NSTimeZone::timeZoneForSecondsFromGMT(offset as isize),
                None => NSTimeZone::localTimeZone(),
            };
            formatter.setTimeZone(Some(&tz));
            let date = NSDate::dateWithTimeIntervalSince1970(unix_secs);
            formatter.stringFromDate(&date).to_string()
        })
    })
}

/// Formats a Unix timestamp using a Foundation localized date-format template
/// (e.g. `"HH:mm"`, `"MMMd"`, `"EMMMd"`, `"E HH:mm"`).
/// Pass `tz_offset_secs = None` for the Mac's local time zone, or `Some(offset)`
/// for a fixed UTC offset in tests.
pub fn format_date_template(
    unix_secs: f64,
    tz_offset_secs: Option<i32>,
    template: &str,
    locale: &str,
) -> String {
    format_date(
        unix_secs,
        tz_offset_secs,
        locale,
        DateKind::Template(template.to_owned()),
    )
}

/// Formats a Unix timestamp as a locale medium date without a time component
/// (e.g. `"Nov 1, 2026"`, `"2026年11月1日"`, `"2026/11/01"`, `"1 Nov 2026"`).
pub fn format_medium_date(unix_secs: f64, tz_offset_secs: Option<i32>, locale: &str) -> String {
    format_date(unix_secs, tz_offset_secs, locale, DateKind::MediumDate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_usd_across_shipped_locales() {
        assert_eq!(format_usd(55.55, "en", 2, 2), "$55.55");
        assert_eq!(format_usd(1234.5, "en", 2, 2), "$1,234.50");
        assert_eq!(format_usd(-0.0, "en", 2, 2), "$0.00");
        assert_eq!(format_usd(5.0, "en", 0, 2), "$5");

        for locale in ["zh-Hans", "zh-Hant", "ja", "ms"] {
            let formatted = format_usd(1234.5, locale, 2, 2);
            assert!(
                formatted.contains("1,234.50"),
                "{locale}: unexpected {formatted:?}"
            );
            assert!(
                formatted.contains('$') || formatted.contains("USD"),
                "{locale}: missing USD marker in {formatted:?}"
            );
        }
        assert_ne!(
            format_usd(55.55, "zh-Hans", 2, 2),
            format_usd(55.55, "en", 2, 2)
        );
        assert_ne!(format_usd(55.55, "ms", 2, 2), format_usd(55.55, "en", 2, 2));
    }

    #[test]
    fn formats_numbers_and_percents_across_shipped_locales() {
        for locale in ["en", "zh-Hans", "zh-Hant", "ja", "ms"] {
            assert_eq!(format_decimal(1234.0, locale, 0, 0), "1,234");
            assert_eq!(format_decimal(28.8, locale, 1, 1), "28.8");
            assert_eq!(format_percent(62.0, locale, 0), "62%");
            assert_eq!(format_percent(100.0, locale, 0), "100%");
            assert_eq!(format_percent(12.5, locale, 1), "12.5%");
        }
    }

    #[test]
    fn formats_dates_across_shipped_locales() {
        // 2026-11-13 02:00 UTC = Fri 10:00 at +08:00.
        let ts = 1_794_535_200.0;
        let tz = Some(8 * 3600);
        assert_eq!(format_date_template(ts, tz, "HH:mm", "en"), "10:00");
        assert_eq!(format_date_template(ts, tz, "MMMd", "en"), "Nov 13");
        assert_eq!(format_date_template(ts, tz, "MMMd", "zh-Hans"), "11月13日");
        assert_eq!(format_date_template(ts, tz, "MMMd", "zh-Hant"), "11月13日");
        assert_eq!(format_date_template(ts, tz, "MMMd", "ja"), "11月13日");
        assert_eq!(format_date_template(ts, tz, "MMMd", "ms"), "13 Nov");

        assert_eq!(format_date_template(ts, tz, "E HH:mm", "en"), "Fri 10:00");
        assert!(format_date_template(ts, tz, "E HH:mm", "ja").contains("10:00"));
        assert!(format_date_template(ts, tz, "E HH:mm", "ms").contains("10:00"));
        assert_ne!(
            format_date_template(ts, tz, "E HH:mm", "ms"),
            format_date_template(ts, tz, "E HH:mm", "en")
        );

        assert_eq!(format_medium_date(ts, Some(0), "en"), "Nov 13, 2026");
        assert_eq!(format_medium_date(ts, Some(0), "zh-Hans"), "2026年11月13日");
        assert_eq!(format_medium_date(ts, Some(0), "zh-Hant"), "2026年11月13日");
        assert_eq!(format_medium_date(ts, Some(0), "ja"), "2026/11/13");
        assert_eq!(format_medium_date(ts, Some(0), "ms"), "13 Nov 2026");
    }
}
