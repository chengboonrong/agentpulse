//! Display formatting for numbers, durations and times.
//!
//! Mac UI display helpers format values for the active app locale using macOS
//! Foundation (`agentpulse_platform_macos`). The `wire_*` helpers keep the
//! version 1 `widget.json` POSIX US-English wire contract expected by iOS,
//! Apple widgets, and Android.

use std::sync::LazyLock;

use agentpulse_core::{Reading, RecordedCost};
use chrono::{DateTime, Local, NaiveDate, Offset, TimeZone};

use crate::localization::active_locale;

/// Shown in place of a value that is not available.
pub const DASH: &str = "—";

// ------------------------------------------------------------ wire (POSIX v1)

/// Version 1 `widget.json` wire format: `950`, `1.2K`, `46K`, `104M`.
/// Always US-English POSIX regardless of active app locale.
pub fn wire_tokens(n: u64) -> String {
    if n < 1_000 {
        return n.to_string();
    }
    let units = [("K", 1e3), ("M", 1e6), ("B", 1e9), ("T", 1e12)];
    for (i, (suffix, div)) in units.iter().enumerate() {
        let v = n as f64 / div;
        let s = if v < 9.95 {
            format!("{v:.1}")
        } else {
            format!("{v:.0}")
        };
        // 999.6K would round to "1000K": move up a unit instead.
        if v < 999.5 || i == units.len() - 1 {
            return format!("{s}{suffix}");
        }
    }
    unreachable!("the last unit always returns")
}

/// Version 1 `widget.json` wire format: `$1.23`, `<$0.01`, `$0.00`.
/// Always US-English POSIX regardless of active app locale.
pub fn wire_cost(usd: f64) -> String {
    if usd > 0.0 && usd < 0.005 {
        "<$0.01".into()
    } else {
        format!("${usd:.2}")
    }
}

/// Version 1 `widget.json` wire format: `≈ $55.55`, `≈ <$0.01`, `$0.00`.
/// Always US-English POSIX regardless of active app locale.
pub fn wire_approx_cost(c: Reading<f64>) -> Option<String> {
    c.value().map(|&v| {
        if v == 0.0 {
            wire_cost(v)
        } else {
            format!("≈ {}", wire_cost(v))
        }
    })
}

// --------------------------------------------------- localized UI formatting

/// Whole number formatted for the active locale (`1,234`).
pub fn integer(n: u64) -> String {
    integer_in(n, &active_locale())
}

pub fn integer_in(n: u64, locale: &str) -> String {
    agentpulse_platform_macos::format_decimal(n as f64, locale, 0, 0)
}

/// Decimal number formatted for the active locale.
pub fn decimal(value: f64, min_fraction: usize, max_fraction: usize) -> String {
    decimal_in(value, min_fraction, max_fraction, &active_locale())
}

pub fn decimal_in(value: f64, min_fraction: usize, max_fraction: usize, locale: &str) -> String {
    agentpulse_platform_macos::format_decimal(value, locale, min_fraction, max_fraction)
}

/// Percentage on the 0..=100 scale formatted for the active locale (`62%`, `12.5%`).
pub fn percent(pct: f64, decimals: usize) -> String {
    percent_in(pct, decimals, &active_locale())
}

pub fn percent_in(pct: f64, decimals: usize, locale: &str) -> String {
    agentpulse_platform_macos::format_percent(pct, locale, decimals)
}

/// Compact token count for the Mac UI (`1.2K`, `104M` in `en`; `1.04亿` in `zh-Hans`;
/// `1.04億` in `zh-Hant`/`ja`; `104J` in `ms`).
pub fn tokens(n: u64) -> String {
    tokens_in(n, &active_locale())
}

pub fn tokens_in(n: u64, locale: &str) -> String {
    let myriad: Option<[(&str, f64); 3]> = match locale {
        "zh-Hans" => Some([("万", 1e4), ("亿", 1e8), ("万亿", 1e12)]),
        "zh-Hant" => Some([("萬", 1e4), ("億", 1e8), ("兆", 1e12)]),
        "ja" => Some([("万", 1e4), ("億", 1e8), ("兆", 1e12)]),
        _ => None,
    };
    if let Some(units) = myriad {
        if n < 10_000 {
            return integer_in(n, locale);
        }
        for (i, (suffix, div)) in units.iter().enumerate() {
            let v = n as f64 / div;
            if v < 9_999.5 || i == units.len() - 1 {
                let s = if v < 9.995 {
                    decimal_in(v, 0, 2, locale)
                } else if v < 99.95 {
                    decimal_in(v, 0, 1, locale)
                } else {
                    decimal_in(v, 0, 0, locale)
                };
                return format!("{s}{suffix}");
            }
        }
        unreachable!("the last unit always returns")
    }
    if n < 1_000 {
        return integer_in(n, locale);
    }
    let units = if locale == "ms" {
        [("K", 1e3), ("J", 1e6), ("B", 1e9), ("T", 1e12)]
    } else {
        [("K", 1e3), ("M", 1e6), ("B", 1e9), ("T", 1e12)]
    };
    for (i, (suffix, div)) in units.iter().enumerate() {
        let v = n as f64 / div;
        // 999.6K would round to "1000K": move up a unit instead.
        if v < 999.5 || i == units.len() - 1 {
            let s = if v < 9.95 {
                decimal_in(v, 1, 1, locale)
            } else {
                decimal_in(v, 0, 0, locale)
            };
            return format!("{s}{suffix}");
        }
    }
    unreachable!("the last unit always returns")
}

/// `45s`, `12m 05s`, `1h 02m`, `2d 03h`.
pub fn duration(ms: u64) -> String {
    let s = ms / 1000;
    match s {
        0..60 => rust_i18n::t!("format.seconds", seconds = s).to_string(),
        60..3_600 => rust_i18n::t!(
            "format.minutes_seconds",
            minutes = s / 60,
            seconds = format!("{:02}", s % 60)
        )
        .to_string(),
        3_600..86_400 => rust_i18n::t!(
            "format.hours_minutes",
            hours = s / 3_600,
            minutes = format!("{:02}", s % 3_600 / 60)
        )
        .to_string(),
        _ => rust_i18n::t!(
            "format.days_hours",
            days = integer(s / 86_400),
            hours = format!("{:02}", s % 86_400 / 3_600)
        )
        .to_string(),
    }
}

/// USD currency formatted for the active locale (`$1.23`, `<$0.01`, `US$1.23`, `USD1.23`).
pub fn cost(usd: f64) -> String {
    cost_in(usd, &active_locale())
}

pub fn cost_in(usd: f64, locale: &str) -> String {
    if usd > 0.0 && usd < 0.005 {
        format!(
            "<{}",
            agentpulse_platform_macos::format_usd(0.01, locale, 2, 2)
        )
    } else {
        agentpulse_platform_macos::format_usd(usd, locale, 2, 2)
    }
}

/// Chart Y-axis USD tick label (`$5`, `$0.05`, `US$5`, `USD5`).
pub fn axis_cost(v: f32) -> String {
    axis_cost_in(v, &active_locale())
}

pub fn axis_cost_in(v: f32, locale: &str) -> String {
    let decimals = (-(v.log10() + 1e-4).floor()).max(0.) as usize;
    agentpulse_platform_macos::format_usd(f64::from(v), locale, decimals, decimals)
}

/// `512 B`, `9.5 KB`, `1.4 GB` (binary units, as Activity Monitor shows them),
/// with locale-formatted numbers.
pub fn bytes(n: u64) -> String {
    bytes_in(n, &active_locale())
}

pub fn bytes_in(n: u64, locale: &str) -> String {
    let units = ["B", "KB", "MB", "GB", "TB"];
    let (mut v, mut i) = (n as f64, 0);
    while v >= 1024.0 && i < units.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    match i {
        0 => format!("{} {}", integer_in(n, locale), units[0]),
        _ if v < 9.95 => format!("{} {}", decimal_in(v, 1, 1, locale), units[i]),
        _ => format!("{} {}", decimal_in(v, 0, 0, locale), units[i]),
    }
}

fn unix_secs(ms: i64) -> Option<f64> {
    let t = DateTime::from_timestamp_millis(ms)?;
    Some(t.timestamp() as f64 + f64::from(t.timestamp_subsec_millis()) / 1000.0)
}

fn month_day_time(secs: f64, tz_offset_secs: Option<i32>, locale: &str) -> String {
    let date =
        agentpulse_platform_macos::format_date_template(secs, tz_offset_secs, "MMMd", locale);
    let time =
        agentpulse_platform_macos::format_date_template(secs, tz_offset_secs, "HH:mm", locale);
    format!("{date} {time}")
}

/// Local start time: `14:05` today, `Nov 12 14:05` / `11月12日 14:05` / `12 Nov 14:05` on another day.
pub fn start_time(ms: i64, now_ms: i64) -> String {
    start_time_in(ms, now_ms, &Local, &active_locale())
}

pub fn start_time_in<Tz: TimeZone>(ms: i64, now_ms: i64, tz: &Tz, locale: &str) -> String {
    match start_time_parts_in(ms, now_ms, tz, locale) {
        (date, Some(time)) => format!("{date} {time}"),
        (only, None) => only,
    }
}

/// Local start time split for two-line table cells: `(time, None)` today,
/// `(date, Some(time))` on another day, or `(DASH, None)` when invalid.
pub fn start_time_parts(ms: i64, now_ms: i64) -> (String, Option<String>) {
    start_time_parts_in(ms, now_ms, &Local, &active_locale())
}

pub fn start_time_parts_in<Tz: TimeZone>(
    ms: i64,
    now_ms: i64,
    tz: &Tz,
    locale: &str,
) -> (String, Option<String>) {
    let (Some(t), Some(now)) = (
        DateTime::from_timestamp_millis(ms),
        DateTime::from_timestamp_millis(now_ms),
    ) else {
        return (DASH.into(), None);
    };
    let secs = t.timestamp() as f64 + f64::from(t.timestamp_subsec_millis()) / 1000.0;
    let offset = tz
        .offset_from_utc_datetime(&t.naive_utc())
        .fix()
        .local_minus_utc();
    let time = agentpulse_platform_macos::format_date_template(secs, Some(offset), "HH:mm", locale);
    let (t, now) = (t.with_timezone(tz), now.with_timezone(tz));
    if t.date_naive() == now.date_naive() {
        (time, None)
    } else {
        let date =
            agentpulse_platform_macos::format_date_template(secs, Some(offset), "MMMd", locale);
        (date, Some(time))
    }
}

/// Local `HH:mm` time label (Usage timeline lanes and axis).
pub fn time_hm(ms: i64) -> String {
    time_hm_in(ms, None, &active_locale())
}

pub fn time_hm_in(ms: i64, tz_offset_secs: Option<i32>, locale: &str) -> String {
    let Some(secs) = unix_secs(ms) else {
        return DASH.into();
    };
    agentpulse_platform_macos::format_date_template(secs, tz_offset_secs, "HH:mm", locale)
}

/// Localized weekday + month + day (`Fri, Nov 13`, `11月13日 周五`, `11月13日(金)`, `Jum, 13 Nov`).
pub fn date_day(ms: i64) -> String {
    date_day_in(ms, None, &active_locale())
}

pub fn date_day_in(ms: i64, tz_offset_secs: Option<i32>, locale: &str) -> String {
    let Some(secs) = unix_secs(ms) else {
        return DASH.into();
    };
    agentpulse_platform_macos::format_date_template(secs, tz_offset_secs, "EMMMd", locale)
}

/// Localized short month + day (`Nov 13`, `11月13日`, `13 Nov`).
pub fn date_short(ms: i64) -> String {
    date_short_in(ms, None, &active_locale())
}

pub fn date_short_in(ms: i64, tz_offset_secs: Option<i32>, locale: &str) -> String {
    let Some(secs) = unix_secs(ms) else {
        return DASH.into();
    };
    agentpulse_platform_macos::format_date_template(secs, tz_offset_secs, "MMMd", locale)
}

/// Plan-limit reset time: localized weekday + `HH:mm` within a week, month + day + `HH:mm` beyond.
pub fn reset_label(at_s: i64, now_ms: i64) -> String {
    reset_label_in(at_s, now_ms, &Local, &active_locale())
}

pub fn reset_label_in<Tz: TimeZone>(at_s: i64, now_ms: i64, tz: &Tz, locale: &str) -> String {
    let Some(at) = DateTime::from_timestamp(at_s, 0) else {
        return DASH.into();
    };
    let offset = tz
        .offset_from_utc_datetime(&at.naive_utc())
        .fix()
        .local_minus_utc();
    let secs = at.timestamp() as f64;
    if (at_s * 1000 - now_ms).abs() < 6 * 86_400_000 {
        agentpulse_platform_macos::format_date_template(secs, Some(offset), "E HH:mm", locale)
    } else {
        month_day_time(secs, Some(offset), locale)
    }
}

/// Formats an ISO `YYYY-MM-DD` date (e.g. a GitHub release date) for the active locale.
pub fn iso_date(ymd: &str) -> String {
    iso_date_in(ymd, &active_locale())
}

pub fn iso_date_in(ymd: &str, locale: &str) -> String {
    let Ok(date) = NaiveDate::parse_from_str(ymd, "%Y-%m-%d") else {
        return ymd.to_owned();
    };
    let Some(dt) = date.and_hms_opt(12, 0, 0) else {
        return ymd.to_owned();
    };
    agentpulse_platform_macos::format_medium_date(dt.and_utc().timestamp() as f64, Some(0), locale)
}

/// `≈ $55.55`: costs are estimates from list prices, except that nothing used
/// costs exactly `$0.00`. None when unpriced.
pub fn approx_cost(c: Reading<f64>) -> Option<String> {
    approx_cost_in(c, &active_locale())
}

pub fn approx_cost_in(c: Reading<f64>, locale: &str) -> Option<String> {
    c.value().map(|&v| {
        if v == 0.0 {
            cost_in(v, locale)
        } else {
            format!("≈ {}", cost_in(v, locale))
        }
    })
}

pub fn unpriced_note(n: u64) -> String {
    rust_i18n::t!(
        if n == 1 {
            "usage.unpriced_one"
        } else {
            "usage.unpriced_many"
        },
        n = integer(n)
    )
    .to_string()
}

/// A dash has no subtotal to qualify. A priced zero does.
pub fn partial_note(cost: Reading<f64>, unpriced: u64) -> Option<String> {
    (unpriced > 0 && cost.value().is_some()).then(|| unpriced_note(unpriced))
}

/// The second line of a Sessions cell has no preceding value on that line.
pub fn session_cost_note(cost: Reading<f64>, unpriced: u64) -> Option<String> {
    (unpriced > 0 && cost.value().is_some()).then(|| {
        rust_i18n::t!("usage.unpriced_suffix", n = integer(unpriced))
            .trim_start_matches(" · ")
            .to_owned()
    })
}

/// Only append a price to existing accessibility labels when it needs qualification.
pub fn cost_label(label: String, cost: Reading<f64>, unpriced: u64) -> String {
    cost_label_with_title(label, cost, unpriced, "common.est_cost")
}

pub fn cost_label_with_title(
    label: String,
    cost: Reading<f64>,
    unpriced: u64,
    title: &'static str,
) -> String {
    if unpriced == 0 {
        return label;
    }
    let Some(amount) = approx_cost(cost) else {
        return label;
    };
    let sep = rust_i18n::t!("common.list_separator");
    format!(
        "{label}{sep}{} {amount}{sep}{}",
        rust_i18n::t!(title),
        unpriced_note(unpriced)
    )
}

/// Same unknown addend as the recorded-cost column. Keep it off the wire.
pub fn compact_cost(cost: Reading<f64>, unpriced: u64) -> Option<String> {
    let mut amount = approx_cost(cost)?;
    if unpriced > 0 {
        amount.push_str(" +?");
    }
    Some(amount)
}

/// Claude Code's own figure: `$1.24`, or `$1.24 +?` when it had no price for
/// some model. Not prefixed with ≈: it is the agent's record, not an estimate.
/// None when not recorded yet.
pub fn recorded_cost(c: Reading<RecordedCost>) -> Option<String> {
    recorded_cost_in(c, &active_locale())
}

pub fn recorded_cost_in(c: Reading<RecordedCost>, locale: &str) -> Option<String> {
    c.value()
        .filter(|c| !c.unknown_models || c.usd != 0.)
        .map(|c| {
            if c.unknown_models {
                format!("{} +?", cost_in(c.usd, locale))
            } else {
                cost_in(c.usd, locale)
            }
        })
}

static HOME: LazyLock<Option<String>> = LazyLock::new(|| std::env::var("HOME").ok());

/// Last component of a project path, "~" for the home folder itself (whose
/// name is the username), or the dash when the path is unknown.
pub fn project_name(path: Option<&str>) -> &str {
    name_under(path, HOME.as_deref())
}

/// The path with the home folder written as `~`, as Finder and Terminal show it.
pub fn display_path(path: &str) -> String {
    tilde_under(path, HOME.as_deref())
}

fn tilde_under(path: &str, home: Option<&str>) -> String {
    let home = home
        .map(|h| h.trim_end_matches('/'))
        .filter(|h| !h.is_empty());
    match home.and_then(|h| path.strip_prefix(h)) {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => format!("~{rest}"),
        _ => path.to_string(),
    }
}

fn name_under<'a>(path: Option<&'a str>, home: Option<&str>) -> &'a str {
    let Some(path) = path.map(|p| p.trim_end_matches('/')) else {
        return DASH;
    };
    if home.is_some_and(|h| !h.is_empty() && h.trim_end_matches('/') == path) {
        return "~";
    }
    path.rsplit('/')
        .next()
        .filter(|n| !n.is_empty())
        .unwrap_or(DASH)
}

#[cfg(test)]
mod tests {
    use chrono::FixedOffset;

    use super::*;

    #[test]
    fn mixed_compact_cost_and_spoken_label_preserve_rounding() {
        for (usd, expected) in [(0., "$0.00"), (0.001, "≈ <$0.01"), (1.236, "≈ $1.24")] {
            let cost = Reading::Estimated(usd);
            assert_eq!(compact_cost(cost, 0).as_deref(), Some(expected));
            assert_eq!(compact_cost(cost, 1).unwrap(), format!("{expected} +?"));
            assert_eq!(
                cost_label("Test".into(), cost, 1),
                format!("Test, Est. cost {expected}, + 1 unpriced record excluded")
            );
            assert_eq!(cost_label("Test".into(), cost, 0), "Test");
        }
        assert_eq!(compact_cost(Reading::Unavailable, 2), None);
        assert_eq!(cost_label("Test".into(), Reading::Unavailable, 2), "Test");
    }

    #[test]
    fn project_names() {
        assert_eq!(project_name(Some("/Users/a/agentpulse/")), "agentpulse");
        assert_eq!(project_name(Some("/")), DASH);
        assert_eq!(project_name(None), DASH);
        let home = Some("/Users/a");
        assert_eq!(name_under(Some("/Users/a"), home), "~");
        assert_eq!(name_under(Some("/Users/a/"), home), "~");
        assert_eq!(name_under(Some("/Users/a"), Some("/Users/a/")), "~");
        assert_eq!(name_under(Some("/Users/a/x"), home), "x");
        assert_eq!(name_under(Some("/Users/ab"), home), "ab");
        assert_eq!(name_under(Some("/Users/a"), None), "a");
        assert_eq!(name_under(Some("/"), Some("")), DASH);
        assert_eq!(tilde_under("/Users/a/x/y", home), "~/x/y");
        assert_eq!(tilde_under("/Users/a", Some("/Users/a/")), "~");
        assert_eq!(tilde_under("/Users/ab/x", home), "/Users/ab/x");
        assert_eq!(tilde_under("/opt/x", home), "/opt/x");
        assert_eq!(tilde_under("/Users/a/x", None), "/Users/a/x");
        assert_eq!(tilde_under("/x", Some("/")), "/x");
        assert_eq!(approx_cost(Reading::Estimated(55.554)).unwrap(), "≈ $55.55");
        assert_eq!(approx_cost(Reading::Unavailable), None);
        assert_eq!(approx_cost(Reading::Estimated(0.0)).unwrap(), "$0.00");
        assert_eq!(approx_cost(Reading::Estimated(0.001)).unwrap(), "≈ <$0.01");
    }

    #[test]
    fn token_counts() {
        assert_eq!(tokens_in(0, "en"), "0");
        assert_eq!(tokens_in(999, "en"), "999");
        assert_eq!(tokens_in(1_000, "en"), "1.0K");
        assert_eq!(tokens_in(1_234, "en"), "1.2K");
        assert_eq!(tokens_in(45_600, "en"), "46K");
        assert_eq!(tokens_in(999_600, "en"), "1.0M");
        assert_eq!(tokens_in(1_234_567, "en"), "1.2M");
        assert_eq!(tokens_in(250_000_000, "en"), "250M");
        assert_eq!(tokens_in(3_000_000_000, "en"), "3.0B");

        assert_eq!(tokens_in(1_234, "zh-Hans"), "1,234");
        assert_eq!(tokens_in(10_000, "zh-Hans"), "1万");
        assert_eq!(tokens_in(45_600, "zh-Hans"), "4.56万");
        assert_eq!(tokens_in(1_234_567, "zh-Hans"), "123万");
        assert_eq!(tokens_in(104_000_000, "zh-Hans"), "1.04亿");
        assert_eq!(tokens_in(1_500_000_000_000, "zh-Hans"), "1.5万亿");

        assert_eq!(tokens_in(45_600, "zh-Hant"), "4.56萬");
        assert_eq!(tokens_in(104_000_000, "zh-Hant"), "1.04億");
        assert_eq!(tokens_in(1_500_000_000_000, "zh-Hant"), "1.5兆");

        assert_eq!(tokens_in(45_600, "ja"), "4.56万");
        assert_eq!(tokens_in(104_000_000, "ja"), "1.04億");
        assert_eq!(tokens_in(1_500_000_000_000, "ja"), "1.5兆");

        assert_eq!(tokens_in(1_234, "ms"), "1.2K");
        assert_eq!(tokens_in(1_234_567, "ms"), "1.2J");
        assert_eq!(tokens_in(104_000_000, "ms"), "104J");
        assert_eq!(tokens_in(3_000_000_000, "ms"), "3.0B");
    }

    #[test]
    fn wire_formatters_stay_posix() {
        assert_eq!(wire_tokens(1_234), "1.2K");
        assert_eq!(wire_tokens(104_000_000), "104M");
        assert_eq!(wire_cost(0.0), "$0.00");
        assert_eq!(wire_cost(0.004), "<$0.01");
        assert_eq!(wire_cost(1234.5), "$1234.50");
        assert_eq!(
            wire_approx_cost(Reading::Estimated(55.554)).as_deref(),
            Some("≈ $55.55")
        );
        assert_eq!(
            wire_approx_cost(Reading::Estimated(0.001)).as_deref(),
            Some("≈ <$0.01")
        );
    }

    #[test]
    fn durations() {
        assert_eq!(duration(0), "0s");
        assert_eq!(duration(45_999), "45s");
        assert_eq!(duration(65_000), "1m 05s");
        assert_eq!(duration(3_720_000), "1h 02m");
        assert_eq!(duration(97_200_000), "1d 03h");
    }

    #[test]
    fn costs() {
        assert_eq!(cost_in(0.0, "en"), "$0.00");
        assert_eq!(cost_in(0.004, "en"), "<$0.01");
        assert_eq!(cost_in(0.005, "en"), "$0.01");
        assert_eq!(cost_in(1.234, "en"), "$1.23");
        assert_eq!(cost_in(1234.5, "en"), "$1,234.50");
        assert_eq!(axis_cost_in(5.0, "en"), "$5");
        assert_eq!(axis_cost_in(0.05, "en"), "$0.05");

        assert_eq!(cost_in(0.004, "zh-Hans"), "<US$0.01");
        assert_eq!(cost_in(1234.5, "zh-Hans"), "US$1,234.50");
        assert_eq!(cost_in(1234.5, "zh-Hant"), "US$1,234.50");
        assert_eq!(cost_in(1234.5, "ja"), "$1,234.50");
        assert_eq!(cost_in(0.004, "ms"), "<USD0.01");
        assert_eq!(cost_in(1234.5, "ms"), "USD1,234.50");
    }

    #[test]
    fn recorded_costs() {
        let rec = |usd, unknown_models, locale| {
            recorded_cost_in(
                Reading::Measured(RecordedCost {
                    usd,
                    as_of_ms: 0,
                    unknown_models,
                }),
                locale,
            )
        };
        assert_eq!(rec(1.244, false, "en").unwrap(), "$1.24");
        assert_eq!(rec(0.0, true, "en"), None);
        assert_eq!(rec(0.0, false, "en").unwrap(), "$0.00");
        assert_eq!(rec(18.1075, true, "en").unwrap(), "$18.11 +?");
        assert_eq!(rec(18.1075, true, "ms").unwrap(), "USD18.11 +?");
        assert_eq!(rec(1234.5, true, "en").unwrap(), "$1,234.50 +?");
        assert_eq!(rec(1234.5, true, "zh-Hans").unwrap(), "US$1,234.50 +?");
        assert_eq!(rec(1234.5, true, "zh-Hant").unwrap(), "US$1,234.50 +?");
        assert_eq!(rec(1234.5, true, "ja").unwrap(), "$1,234.50 +?");
        assert_eq!(rec(1234.5, true, "ms").unwrap(), "USD1,234.50 +?");
        assert_eq!(
            approx_cost_in(Reading::Estimated(1372.5), "en").as_deref(),
            Some("≈ $1,372.50")
        );
        assert_eq!(
            approx_cost_in(Reading::Estimated(1372.5), "zh-Hans").as_deref(),
            Some("≈ US$1,372.50")
        );
        assert_eq!(
            approx_cost_in(Reading::Estimated(1372.5), "zh-Hant").as_deref(),
            Some("≈ US$1,372.50")
        );
        assert_eq!(
            approx_cost_in(Reading::Estimated(1372.5), "ja").as_deref(),
            Some("≈ $1,372.50")
        );
        assert_eq!(
            approx_cost_in(Reading::Estimated(1372.5), "ms").as_deref(),
            Some("≈ USD1,372.50")
        );
        assert_eq!(recorded_cost(Reading::Unavailable), None);
    }

    #[test]
    fn byte_sizes() {
        assert_eq!(bytes_in(512, "en"), "512 B");
        assert_eq!(bytes_in(9_728, "en"), "9.5 KB");
        assert_eq!(bytes_in(300 * 1024 * 1024, "en"), "300 MB");
        assert_eq!(bytes_in(1_503_238_554, "en"), "1.4 GB");
        assert_eq!(bytes_in(1_000, "ms"), "1,000 B");
    }

    #[test]
    fn start_times_and_dates() {
        let tz = FixedOffset::east_opt(8 * 3600).unwrap();
        // 2026-11-13 02:00 UTC = 10:00 at +08:00.
        let t = 1_794_535_200_000;
        assert_eq!(start_time_in(t, t + 3_600_000, &tz, "en"), "10:00");
        assert_eq!(start_time_in(t, t + 86_400_000, &tz, "en"), "Nov 13 10:00");
        assert_eq!(
            start_time_in(t, t + 86_400_000, &tz, "zh-Hans"),
            "11月13日 10:00"
        );
        assert_eq!(
            start_time_in(t, t + 86_400_000, &tz, "zh-Hant"),
            "11月13日 10:00"
        );
        assert_eq!(
            start_time_in(t, t + 86_400_000, &tz, "ja"),
            "11月13日 10:00"
        );
        assert_eq!(start_time_in(t, t + 86_400_000, &tz, "ms"), "13 Nov 10:00");
        assert_eq!(start_time_in(i64::MAX, t, &tz, "en"), DASH);

        // Two-digit month + two-digit day (2026-12-25 07:26 UTC = 15:26 at +08:00) splits cleanly
        // into date on top and time below so CJK dates never clip in the Sessions table.
        let dec25 = tz
            .with_ymd_and_hms(2026, 12, 25, 15, 26, 0)
            .unwrap()
            .timestamp_millis();
        let dec26 = dec25 + 86_400_000;
        assert_eq!(
            start_time_parts_in(dec25, dec25 + 3_600_000, &tz, "zh-Hans"),
            ("15:26".into(), None)
        );
        for (locale, expected_date) in [
            ("en", "Dec 25"),
            ("zh-Hans", "12月25日"),
            ("zh-Hant", "12月25日"),
            ("ja", "12月25日"),
            ("ms", "25 Dis"),
        ] {
            assert_eq!(
                start_time_parts_in(dec25, dec26, &tz, locale),
                (expected_date.into(), Some("15:26".into())),
                "locale {locale}"
            );
        }
        assert_eq!(
            start_time_parts_in(i64::MAX, dec26, &tz, "en"),
            (DASH.into(), None)
        );

        let at = 1_794_535_200;
        assert_eq!(
            reset_label_in(at, (at - 3_600) * 1000, &tz, "en"),
            "Fri 10:00"
        );
        assert_eq!(
            reset_label_in(at, (at - 7 * 86_400) * 1000, &tz, "en"),
            "Nov 13 10:00"
        );
        assert_eq!(
            reset_label_in(at, (at - 3_600) * 1000, &tz, "ms"),
            "Jum 10:00"
        );
        assert_eq!(
            reset_label_in(at, (at - 3_600) * 1000, &tz, "ja"),
            "金 10:00"
        );

        assert_eq!(iso_date_in("2026-11-01", "en"), "Nov 1, 2026");
        assert_eq!(iso_date_in("2026-11-01", "zh-Hans"), "2026年11月1日");
        assert_eq!(iso_date_in("2026-11-01", "zh-Hant"), "2026年11月1日");
        assert_eq!(iso_date_in("2026-11-01", "ja"), "2026/11/01");
        assert_eq!(iso_date_in("2026-11-01", "ms"), "1 Nov 2026");
        assert_eq!(iso_date_in("not-a-date", "en"), "not-a-date");
    }
}
