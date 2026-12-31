//! System language selection and translation catalog checks.

pub const LOCALES: [&str; 5] = ["en", "zh-Hans", "zh-Hant", "ja", "ms"];

pub fn initialize() {
    let locale = std::env::var("AGENTPULSE_LOCALE")
        .ok()
        .filter(|value| LOCALES.contains(&value.as_str()))
        .unwrap_or_else(agentpulse_platform_macos::preferred_locale);
    rust_i18n::set_locale(&locale);
}

/// Active app locale identifier, normalized to a shipped locale (`"en"` fallback).
pub fn active_locale() -> String {
    let current = rust_i18n::locale();
    if LOCALES.contains(&current.as_ref()) {
        current.to_owned()
    } else {
        "en".into()
    }
}

// Render only the local path the user needs, without terminal control sequences
// or extra lines. Keep ordinary non-ASCII directory names readable.
fn display_path(path: &std::path::Path) -> String {
    let mut out = String::new();
    for ch in path.to_string_lossy().chars() {
        if ch.is_control() || matches!(ch, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}') {
            out.extend(ch.escape_default());
        } else {
            out.push(ch);
        }
    }
    out
}

pub fn backup_saved(path: &std::path::Path) -> String {
    rust_i18n::t!("backup.saved", path = display_path(path)).to_string()
}

pub fn history_error(err: &anyhow::Error, dir: &std::path::Path) -> String {
    use agentpulse_storage::{BackupReceipt, OpenIssue, OpenIssue::*};
    let receipt = err.downcast_ref::<BackupReceipt>();
    let folder = display_path(match receipt {
        Some(
            BackupReceipt::Unconfirmed(p) | BackupReceipt::Saved(p) | BackupReceipt::Upgraded(p),
        ) => p.parent().unwrap_or(dir),
        None => dir,
    });
    let issue = OpenIssue::classify(err);
    let mut message = match issue {
        Busy => rust_i18n::t!("backup.busy", folder = folder),
        Space => rust_i18n::t!("backup.space", folder = folder),
        Access => rust_i18n::t!("backup.access", folder = folder),
        Destination => rust_i18n::t!("backup.destination", folder = folder),
        Link => rust_i18n::t!("backup.link", folder = folder),
        Missing => rust_i18n::t!("backup.missing", folder = folder),
        Orphan => rust_i18n::t!("backup.orphan", folder = folder),
        Invalid => rust_i18n::t!("backup.invalid", folder = folder),
        Version { found, latest } => rust_i18n::t!(
            "backup.version",
            folder = folder,
            found = found,
            latest = latest
        ),
        Migration(step) => rust_i18n::t!("backup.migration", folder = folder, step = step),
        Commit => rust_i18n::t!("backup.commit", folder = folder),
        Setup => rust_i18n::t!("backup.setup", folder = folder),
        Io => rust_i18n::t!("backup.io", folder = folder),
    }
    .to_string();
    if issue != Commit && err.downcast_ref::<OpenIssue>() == Some(&Commit) {
        message.push(' ');
        message.push_str(&rust_i18n::t!("backup.commit", folder = folder));
    }
    if let Some(info) = receipt {
        message.push(' ');
        match info {
            BackupReceipt::Unconfirmed(path) => message.push_str(&rust_i18n::t!(
                "backup.unconfirmed",
                path = display_path(path)
            )),
            BackupReceipt::Saved(path) => message.push_str(&backup_saved(path)),
            BackupReceipt::Upgraded(path) => {
                message.push_str(&rust_i18n::t!("backup.upgraded"));
                message.push(' ');
                message.push_str(&backup_saved(path));
            }
        }
    }
    message
}

/// Present the platform transport's diagnostic codes in the app's language.
/// OS-provided descriptions remain intact (Foundation already localizes them).
pub fn network_error(error: String) -> String {
    if error == "bad URL" {
        return rust_i18n::t!("common.bad_url").to_string();
    }
    let Some(detail) = error.strip_prefix("network error: ") else {
        return error;
    };
    let detail = match detail {
        "not an HTTP response" => rust_i18n::t!("common.network_not_http"),
        "no response" => rust_i18n::t!("common.network_no_response"),
        "timed out" => rust_i18n::t!("common.network_timeout"),
        other => std::borrow::Cow::Borrowed(other),
    };
    rust_i18n::t!("common.network_error", error = detail).to_string()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    // Each catalog uses grouped dotted keys and JSON-quoted YAML scalar values.
    // Parse this deliberately small YAML subset without another dependency.
    fn catalog(source: &str) -> BTreeMap<String, String> {
        let mut map = BTreeMap::new();
        for line in source.lines().filter(|line| !line.trim().is_empty()) {
            let (key, value) = line.split_once(": ").expect("key: value");
            let prev = map.insert(
                key.to_string(),
                serde_json::from_str(value).expect("quoted YAML scalar"),
            );
            assert!(prev.is_none(), "duplicate key: {key}");
        }
        map
    }

    #[test]
    fn catalogs_have_matching_keys_placeholders_and_translations() {
        let named = [
            ("en", include_str!("../locales/en.yml")),
            ("zh-Hans", include_str!("../locales/zh-Hans.yml")),
            ("zh-Hant", include_str!("../locales/zh-Hant.yml")),
            ("ja", include_str!("../locales/ja.yml")),
            ("ms", include_str!("../locales/ms.yml")),
        ];
        let catalogs: Vec<(&str, BTreeMap<String, String>)> = named
            .into_iter()
            .map(|(loc, src)| (loc, catalog(src)))
            .collect();
        let english = &catalogs[0].1;

        // Every cat coat, sprint runner, and runner colour must exist in the catalog.
        for coat in agentpulse_animation::COATS {
            let key = format!("cats.coat_{}", coat.id.replace('-', "_"));
            assert!(english.contains_key(&key), "missing coat key: {key}");
        }
        for runner in agentpulse_animation::SprintRunner::ALL {
            let key = format!("settings.runner_{}", runner.id());
            assert!(english.contains_key(&key), "missing runner key: {key}");
            for colour in runner.colours() {
                let ckey = format!("appearance.colour_{}", colour.id);
                assert!(
                    english.contains_key(&ckey),
                    "missing runner colour key: {ckey}"
                );
            }
        }

        // Keys intentionally identical to English in specific locales (brand names,
        // technical abbreviations, shared Malay loanwords, or placeholder-only templates).
        let allowed_same = |loc: &str, key: &str| -> bool {
            if matches!(
                key,
                "common.claude_code" | "overview.cpu" | "overview.gpu" | "cleanup.action_name"
            ) {
                return true;
            }
            match loc {
                "ja" => key == "strip.tag_sleep",
                "ms" => matches!(
                    key,
                    "cleanup.minutes"
                        | "cleanup.pressure_normal"
                        | "common.list_separator"
                        | "common.model"
                        | "common.status"
                        | "format.minutes"
                        | "format.minutes_seconds"
                        | "format.seconds"
                        | "menubar.accessibility"
                        | "menubar.minutes"
                        | "menubar.output"
                        | "overview.ram"
                        | "strip.cpu_ram"
                        | "strip.tag_sleep"
                        | "usage.input"
                        | "usage.output"
                ),
                _ => false,
            }
        };

        fn arguments(text: &str) -> Vec<&str> {
            let mut args: Vec<_> = text
                .split("%{")
                .skip(1)
                .map(|part| part.split('}').next().unwrap())
                .collect();
            args.sort_unstable();
            args
        }
        for (loc, translated) in &catalogs[1..] {
            assert_eq!(
                english.keys().collect::<Vec<_>>(),
                translated.keys().collect::<Vec<_>>(),
                "keys mismatch in {loc}"
            );
            for (key, en_val) in english {
                let val = &translated[key];
                assert!(!val.trim().is_empty(), "empty translation in {loc}: {key}");
                assert_eq!(
                    arguments(en_val),
                    arguments(val),
                    "arguments mismatch in {loc}: {key}"
                );
                if val == en_val {
                    assert!(
                        allowed_same(loc, key),
                        "untranslated English copy in {loc}: {key} = {val:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn translated_formats_and_ui() {
        // A child test process isolates rust-i18n's global locale from all other tests.
        const CHILD: &str = "AGENTPULSE_LOCALE_TEST_CHILD";
        if std::env::var_os(CHILD).is_none() {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "localization::tests::translated_formats_and_ui",
                    "--nocapture",
                ])
                .env(CHILD, "1")
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            return;
        }
        struct Restore;
        impl Drop for Restore {
            fn drop(&mut self) {
                rust_i18n::set_locale("en");
            }
        }
        let _restore = Restore;

        // Build a representative snapshot to verify both localized Mac UI formatting
        // and the strictly POSIX v1 widget.json wire contract across every shipped locale.
        let mut limits = std::collections::BTreeMap::new();
        limits.insert(
            agentpulse_core::Provider::ClaudeCode,
            agentpulse_core::RateLimits {
                ts_ms: 1_794_535_200_000,
                plan_type: Some("pro".into()),
                primary: Some(agentpulse_core::RateWindow {
                    used_percent: 62.0,
                    window_minutes: Some(300),
                    resets_at_s: Some(1_794_540_000),
                }),
                secondary: None,
            },
        );
        let snap = crate::collector::Snapshot {
            taken_at_ms: 1_794_535_200_000,
            sessions: vec![agentpulse_core::AgentSession {
                provider: agentpulse_core::Provider::ClaudeCode,
                session_id: "s1".into(),
                project_path: Some("/work/demo".into()),
                model: Some("claude-sonnet-4-5".into()),
                status: agentpulse_core::SessionStatus::Active,
                started_at_ms: Some(1_794_534_000_000),
                last_activity_at_ms: Some(1_794_535_100_000),
                ended_at_ms: None,
                active_ms: 60_000,
                tokens: agentpulse_core::TokenUsage {
                    output: 1_500,
                    ..Default::default()
                },
                cost_usd: agentpulse_core::Reading::Estimated(1.234),
                unpriced_events: 0,
                output_rate: 28.8,
                process: None,
                resources: agentpulse_core::Reading::Unavailable,
                recorded_cost: agentpulse_core::Reading::Unavailable,
            }],
            today_tokens: agentpulse_core::TokenUsage {
                input: 104_000_000,
                ..Default::default()
            },
            today_cost_usd: agentpulse_core::Reading::Estimated(55.554),
            today_unpriced_events: 0,
            output_rate: 28.84,
            rate_history: vec![],
            agents_cpu_percent: Some(42.0),
            agents_rss_bytes: Some(1_503_238_554),
            system_gpu_percent: agentpulse_core::Reading::Unavailable,
            indexing: false,
            errors: vec![],
            usage: None,
            limits,
            detail: None,
            cleanup: Default::default(),
        };

        let tz = chrono::FixedOffset::east_opt(8 * 3600).unwrap();
        let t_ms = 1_794_535_200_000;
        let next_day_ms = t_ms + 86_400_000;

        for locale in super::LOCALES {
            rust_i18n::set_locale(locale);
            use agentpulse_storage::OpenIssue::*;
            for issue in [
                Busy,
                Space,
                Access,
                Destination,
                Link,
                Missing,
                Orphan,
                Invalid,
                Version {
                    found: 8,
                    latest: 7,
                },
                Migration(4),
                Commit,
                Setup,
                Io,
            ] {
                let err = anyhow::Error::new(issue);
                let message =
                    super::history_error(&err, std::path::Path::new("/synthetic/history"));
                assert!(message.contains("/synthetic/history"));
                assert_eq!(message.lines().count(), 1);
                assert!(!message.contains("%{"));
                match issue {
                    Version { .. } => assert!(message.contains('8') && message.contains('7')),
                    Migration(_) => assert!(message.contains('4')),
                    _ => (),
                }
            }
            use agentpulse_storage::BackupReceipt;
            let saved = std::path::PathBuf::from("/real/履歴\r\n\x1b/agentpulse-schema-6-id.db");
            for info in [
                BackupReceipt::Unconfirmed(saved.clone()),
                BackupReceipt::Saved(saved.clone()),
                BackupReceipt::Upgraded(saved.clone()),
            ] {
                let confirmed = !matches!(&info, BackupReceipt::Unconfirmed(_));
                let err = anyhow::anyhow!("sensitive SQL").context(info);
                let text = super::history_error(&err, std::path::Path::new("/alias"));
                assert_eq!(text.matches("agentpulse-schema-6-id.db").count(), 1);
                assert_eq!(text.contains(&super::backup_saved(&saved)), confirmed);
                assert!(!text.chars().any(char::is_control));
                assert!(!text.contains("sensitive SQL"));
                assert!(!text.contains("/alias"));
            }
            assert_eq!(super::active_locale(), locale);

            // CRITICAL INVARIANT: widget.json / phone wire payload stays strictly v1 POSIX
            // regardless of active Mac app locale.
            let wire = crate::widget_export::phone_payload(
                &snap,
                &crate::settings::Looks::default(),
                crate::settings::Animation::default(),
            );
            assert_eq!(wire.today.tokens, "104M", "wire tokens in {locale}");
            assert_eq!(wire.today.cost, "≈ $55.55", "wire cost in {locale}");
            assert_eq!(
                wire.today.cost_note, "estimate, API list prices",
                "wire cost_note in {locale}"
            );
            assert_eq!(wire.output_rate, "28.8 tok/s", "wire rate in {locale}");
            assert_eq!(
                wire.sessions[0].tokens, "1.5K",
                "wire session tokens in {locale}"
            );
            assert_eq!(
                wire.sessions[0].cost, "≈ $1.23",
                "wire session cost in {locale}"
            );
            assert_eq!(wire.sessions[0].status, "Active", "wire status in {locale}");
            assert_eq!(
                wire.limit.as_ref().unwrap().label,
                "Claude Code 5h",
                "wire limit label in {locale}"
            );
            assert_eq!(
                wire.limits[0].label, "Claude Code 5h",
                "wire limits label in {locale}"
            );
            assert_eq!(crate::menubar::short_window(Some(10_080)), "weekly");
            assert_eq!(crate::menubar::short_window(Some(300)), "5h");
        }

        // Locale-specific UI display formatting checks.
        rust_i18n::set_locale("ja");
        assert_eq!(crate::format::duration(725_000), "12分05秒");
        assert_eq!(crate::format::tokens(104_000_000), "1.04億");
        assert_eq!(crate::format::cost(1234.5), "$1,234.50");
        assert_eq!(
            crate::format::start_time_in(t_ms, next_day_ms, &tz, "ja"),
            "11月13日 10:00"
        );
        assert_eq!(crate::format::iso_date("2026-11-01"), "2026/11/01");
        assert_eq!(
            super::network_error("network error: timed out".into()),
            "ネットワークエラー：タイムアウトしました"
        );
        assert_eq!(rust_i18n::t!("overview.title"), "概要");

        rust_i18n::set_locale("zh-Hans");
        assert_eq!(crate::format::tokens(104_000_000), "1.04亿");
        assert_eq!(crate::format::cost(55.554), "US$55.55");
        assert_eq!(crate::format::iso_date("2026-11-01"), "2026年11月1日");
        assert_eq!(rust_i18n::t!("overview.title"), "概览");

        rust_i18n::set_locale("zh-Hant");
        assert_eq!(crate::format::tokens(104_000_000), "1.04億");
        assert_eq!(crate::format::cost(55.554), "US$55.55");
        assert_eq!(crate::format::iso_date("2026-11-01"), "2026年11月1日");
        assert_eq!(rust_i18n::t!("overview.title"), "總覽");

        rust_i18n::set_locale("ms");
        assert_eq!(crate::format::tokens(104_000_000), "104J");
        assert_eq!(crate::format::cost(55.554), "USD55.55");
        assert_eq!(
            crate::format::start_time_in(t_ms, next_day_ms, &tz, "ms"),
            "13 Nov 10:00"
        );
        assert_eq!(crate::format::iso_date("2026-11-01"), "1 Nov 2026");
        assert_eq!(rust_i18n::t!("overview.title"), "Ringkasan");

        rust_i18n::set_locale("unavailable-language");
        assert_eq!(super::active_locale(), "en");
        assert_eq!(crate::format::cost(55.554), "$55.55");
        assert_eq!(rust_i18n::t!("overview.title"), "Overview");
    }
}
