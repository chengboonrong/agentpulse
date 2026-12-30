//! Estimated USD cost of one API response, from a price table that is data
//! (`pricing.toml`), not logic.

use std::collections::HashMap;
use std::path::Path;

use agentpulse_core::UsageEvent;
use anyhow::Context;
use serde::Deserialize;

const BUILTIN: &str = include_str!("../pricing.toml");

/// USD per million tokens.
#[derive(Clone, Copy, Debug, Deserialize)]
struct Rates {
    input: f64,
    output: f64,
    cache_write_5m: f64,
    cache_write_30m: Option<f64>,
    cache_write_1h: f64,
    cache_read: f64,
}

impl Rates {
    fn write_cost(&self, short: u64, hour: u64, half_hour: u64) -> Option<f64> {
        if self.cache_write_30m.is_some() && (short > 0 || hour > 0) {
            return None;
        }
        let codex = if half_hour > 0 {
            half_hour as f64 * self.cache_write_30m?
        } else {
            0.
        };
        Some(short as f64 * self.cache_write_5m + hour as f64 * self.cache_write_1h + codex)
    }
}

#[derive(Debug, Deserialize)]
struct LongContext {
    threshold: u64,
    #[serde(flatten)]
    rates: Rates,
}

#[derive(Debug, Deserialize)]
struct Model {
    id: String,
    #[serde(flatten)]
    rates: Rates,
    long_context: Option<LongContext>,
    fast_available: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct File {
    fast_multiplier: f64,
    us_inference_multiplier: f64,
    model: Vec<Model>,
}

#[derive(Debug)]
pub struct PriceBook {
    fast_multiplier: f64,
    us_inference_multiplier: f64,
    models: HashMap<String, Model>,
}

impl PriceBook {
    pub fn builtin() -> Self {
        Self::from_toml(BUILTIN).expect("embedded pricing.toml is valid")
    }

    pub fn from_toml(text: &str) -> anyhow::Result<Self> {
        let file: File = toml::from_str(text).context("invalid price table")?;
        Ok(Self {
            fast_multiplier: file.fast_multiplier,
            us_inference_multiplier: file.us_inference_multiplier,
            models: file.model.into_iter().map(|m| (m.id.clone(), m)).collect(),
        })
    }

    /// `path` exists → that file replaces the built-in table; otherwise built-in.
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        if !path.exists() {
            return Ok(Self::builtin());
        }
        let text =
            std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        Self::from_toml(&text).with_context(|| format!("in {}", path.display()))
    }

    /// Exact id, or an id followed by `-` or `@` and an 8-digit date snapshot.
    /// Never a prefix match: `claude-opus-4-9` is not `claude-opus-4`.
    fn lookup(&self, model: &str) -> Option<&Model> {
        if let Some(m) = self.models.get(model) {
            return Some(m);
        }
        let (base, date) = model.split_at_checked(model.len().checked_sub(8)?)?;
        let base = base.strip_suffix(['-', '@'])?;
        if !date.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        self.models.get(base)
    }

    /// Net USD caching saved against sending the same tokens as input, at the
    /// model's standard rates: what cache reads saved minus what cache writes
    /// cost above input. None when unpriced.
    // ponytail: standard rates only; long-context and fast requests differ.
    pub fn net_cache_saving(
        &self,
        model: &str,
        cache_read: u64,
        cache_write_5m: u64,
        cache_write_1h: u64,
        cache_write_30m: u64,
    ) -> Option<f64> {
        let r = self.lookup(model)?.rates;
        let write_cost = r.write_cost(cache_write_5m, cache_write_1h, cache_write_30m)?;
        let writes = cache_write_5m + cache_write_1h + cache_write_30m;
        Some(
            (cache_read as f64 * (r.input - r.cache_read) + writes as f64 * r.input - write_cost)
                / 1e6,
        )
    }

    /// Prompt size above which the model's long-context rates apply.
    pub fn long_context_threshold(&self, model: &str) -> Option<u64> {
        Some(self.lookup(model)?.long_context.as_ref()?.threshold)
    }

    /// Estimated USD for one response, or None when the model or its service
    /// tier has no price. The agent's own charge, when it recorded one, wins.
    pub fn cost(&self, event: &UsageEvent) -> Option<f64> {
        if let Some(usd) = event.recorded_usd {
            return Some(usd);
        }
        if event.unknown_tier {
            return None;
        }
        let model = self.lookup(&event.model)?;
        if event.fast && model.fast_available == Some(false) {
            return None;
        }
        let u = &event.usage;
        let r = match &model.long_context {
            Some(lc) if u.prompt() > lc.threshold => &lc.rates,
            _ => &model.rates,
        };
        let mut usd = (u.input as f64 * r.input
            + u.output as f64 * r.output
            + r.write_cost(u.cache_write_5m, u.cache_write_1h, u.cache_write_30m)?
            + u.cache_read as f64 * r.cache_read)
            / 1e6;
        if event.fast {
            usd *= self.fast_multiplier;
        }
        if event.us_inference {
            usd *= self.us_inference_multiplier;
        }
        Some(usd)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use agentpulse_core::TokenUsage;

    fn ev(model: &str, usage: TokenUsage) -> UsageEvent {
        UsageEvent {
            event_id: "e".into(),
            session_id: "s".into(),
            model: model.into(),
            ts_ms: 0,
            usage,
            fast: false,
            us_inference: false,
            unknown_tier: false,
            recorded_usd: None,
        }
    }

    fn input(n: u64) -> TokenUsage {
        TokenUsage {
            input: n,
            ..Default::default()
        }
    }

    fn close(a: Option<f64>, b: f64) {
        let a = a.expect("priced");
        assert!((a - b).abs() < 1e-9, "{a} != {b}");
    }

    #[test]
    fn reproduces_claude_code_recorded_costs() {
        let book = PriceBook::builtin();
        let usage = TokenUsage {
            input: 16,
            output: 1802,
            cache_read: 589_366,
            cache_write_1h: 109_774,
            cache_write_5m: 0,
            cache_write_30m: 0,
        };
        close(book.cost(&ev("claude-sonnet-5-5", usage)), 0.5160846);
        let usage = TokenUsage {
            input: 1177,
            output: 16,
            ..Default::default()
        };
        close(book.cost(&ev("claude-haiku-5-5", usage)), 0.0001257);
    }

    #[test]
    fn long_context_switches_exactly_above_threshold() {
        let book = PriceBook::builtin();
        close(
            book.cost(&ev("claude-haiku-5-5", input(100_000))),
            100_000.0 * 0.10 / 1e6,
        );
        close(
            book.cost(&ev("claude-haiku-5-5", input(100_001))),
            100_001.0 * 0.50 / 1e6,
        );
        // Output tokens are not part of the prompt.
        let usage = TokenUsage {
            input: 100_000,
            output: 10,
            ..Default::default()
        };
        close(
            book.cost(&ev("claude-haiku-5-5", usage)),
            (100_000.0 * 0.10 + 10.0 * 0.50) / 1e6,
        );
        // Models without a tier never switch.
        close(
            book.cost(&ev("claude-sonnet-5-5", input(500_000))),
            500_000.0 * 2.0 / 1e6,
        );
    }

    #[test]
    fn fast_and_us_multipliers() {
        let book = PriceBook::builtin();
        let base = 1_000_000.0 * 2.0 / 1e6;
        let mut e = ev("claude-sonnet-5-5", input(1_000_000));
        close(book.cost(&e), base);
        e.fast = true;
        close(book.cost(&e), base * 2.0);
        e.fast = false;
        e.us_inference = true;
        close(book.cost(&e), base * 1.1);
        e.fast = true;
        close(book.cost(&e), base * 2.0 * 1.1);
    }

    #[test]
    fn recorded_charge_replaces_the_price_table() {
        let book = PriceBook::builtin();
        let mut e = ev("model-not-in-the-table", input(1_000_000));
        assert_eq!(book.cost(&e), None);
        e.recorded_usd = Some(1.5509);
        close(book.cost(&e), 1.5509);
        // Even for a priced model.
        e.model = "gpt-6.1-sol".into();
        close(book.cost(&e), 1.5509);
    }

    /// A Codex response as the adapter maps it: `input` excludes cached
    /// input, so the prompt is input + cache_read, the request's input_tokens.
    fn codex(model: &str, input_tokens: u64, cached: u64, output: u64) -> UsageEvent {
        ev(
            model,
            TokenUsage {
                input: input_tokens - cached,
                cache_read: cached,
                output,
                ..Default::default()
            },
        )
    }

    #[test]
    fn codex_long_context_starts_above_272k_prompt_tokens() {
        let book = PriceBook::builtin();
        // 272,000 prompt tokens, 200,000 of them cached: standard rates.
        close(
            book.cost(&codex("gpt-6.1-sol", 272_000, 200_000, 1_000)),
            (72_000.0 * 2.0 + 200_000.0 * 0.10 + 1_000.0 * 10.0) / 1e6,
        );
        // One more prompt token, cached or not, switches every bucket.
        close(
            book.cost(&codex("gpt-6.1-sol", 272_001, 200_001, 1_000)),
            (72_000.0 * 4.0 + 200_001.0 * 0.20 + 1_000.0 * 15.0) / 1e6,
        );
        // Output never counts toward the threshold.
        close(
            book.cost(&codex("gpt-6-astra", 272_000, 0, 500_000)),
            (272_000.0 * 10.0 + 500_000.0 * 50.0) / 1e6,
        );
        close(
            book.cost(&codex("gpt-6-luna", 1_000_000, 0, 0)),
            1_000_000.0 * 0.20 / 1e6,
        );
    }

    #[test]
    fn codex_fast_tier_doubles_and_unknown_tier_is_unpriced() {
        let book = PriceBook::builtin();
        let mut e = codex("gpt-6.1-terra", 100_000, 40_000, 2_000);
        let base = (60_000.0 * 1.0 + 40_000.0 * 0.05 + 2_000.0 * 5.0) / 1e6;
        close(book.cost(&e), base);
        e.fast = true;
        close(book.cost(&e), base * 2.0);
        e.fast = false;
        e.unknown_tier = true;
        assert_eq!(book.cost(&e), None);
    }

    #[test]
    fn cache_saving_and_long_context_threshold() {
        let book = PriceBook::builtin();
        // 1M reads save input − read; writes cost their premium over input.
        close(
            book.net_cache_saving("claude-sonnet-5-5", 1_000_000, 0, 0, 0),
            2.0 - 0.1,
        );
        close(
            book.net_cache_saving("claude-sonnet-5-5", 1_000_000, 1_000_000, 1_000_000, 0),
            (2.0 - 0.1) - (2.5 - 2.0) - (4.0 - 2.0),
        );
        // Writes alone are a net loss.
        close(
            book.net_cache_saving("claude-sonnet-5-5", 0, 2_000_000, 0, 0),
            -1.0,
        );
        close(
            book.net_cache_saving("gpt-6.1-sol-20261101", 1_000_000, 0, 0, 0),
            2.0 - 0.1,
        );
        assert_eq!(book.net_cache_saving("gpt-5", 1, 1, 1, 0), None);
        assert_eq!(book.long_context_threshold("gpt-6.1-sol"), Some(272_000));
        assert_eq!(
            book.long_context_threshold("claude-haiku-5-5"),
            Some(100_000)
        );
        assert_eq!(book.long_context_threshold("claude-sonnet-5-5"), None);
        assert_eq!(book.long_context_threshold("gpt-5"), None);
    }

    #[test]
    fn date_suffix_matches_only_exact_snapshots() {
        let book = PriceBook::builtin();
        close(
            book.cost(&ev("claude-haiku-4-5-20251001", input(1_000_000))),
            1.0,
        );
        close(
            book.cost(&ev("claude-opus-4-5@20251101", input(1_000_000))),
            5.0,
        );
        close(book.cost(&ev("claude-opus-4-5", input(1_000_000))), 5.0);
        assert_eq!(book.cost(&ev("claude-opus-4-9", input(1))), None);
        assert_eq!(book.cost(&ev("claude-opus-4-5-2025110", input(1))), None);
        assert_eq!(book.cost(&ev("claude-opus-4-5-2025110x", input(1))), None);
        assert_eq!(book.cost(&ev("claude-opus-4-5_20251101", input(1))), None);
        assert_eq!(book.cost(&ev("gpt-5", input(1))), None);
        assert_eq!(book.cost(&ev("<synthetic>", input(1))), None);
        assert_eq!(book.cost(&ev("é", input(1))), None);
    }

    #[test]
    fn current_claude_buckets_and_tiers() {
        let book = PriceBook::builtin();
        let mut e = ev(
            "claude-opus-5-6",
            TokenUsage {
                input: 10,
                output: 20,
                cache_write_5m: 30,
                cache_write_30m: 0,
                cache_write_1h: 40,
                cache_read: 50,
            },
        );
        close(book.cost(&e), 920. / 1e6);
        e.us_inference = true;
        e.fast = true;
        close(book.cost(&e), 920. * 2. * 1.1 / 1e6);
        e.model = "claude-sonnet-5-6".into();
        assert_eq!(book.cost(&e), None);
        e.fast = false;
        close(book.cost(&e), 460. * 1.1 / 1e6);
        e.model = "claude-sonnet-5-7".into();
        assert_eq!(book.cost(&e), None);
    }

    #[test]
    fn codex_default_writes_follow_context_and_fast_tiers() {
        let book = PriceBook::builtin();
        for (id, rate) in [
            ("gpt-6.3-astra", 10.),
            ("gpt-6.2-astra", 10.),
            ("gpt-6.2-sol", 2.5),
            ("gpt-6-astra", 12.5),
            ("gpt-6.1-sol", 2.5),
            ("gpt-6.1-terra", 1.25),
            ("gpt-6-sol", 2.5),
            ("gpt-6-luna", 0.125),
        ] {
            let mut e = ev(
                id,
                TokenUsage {
                    cache_write_30m: 272_000,
                    ..Default::default()
                },
            );
            close(book.cost(&e), rate * 0.272);
            e.usage.cache_write_30m += 1;
            e.fast = true;
            close(book.cost(&e), rate * 0.272001 * 4.);
            e.unknown_tier = true;
            assert_eq!(book.cost(&e), None);
            close(book.net_cache_saving(id, 0, 0, 0, 1_000_000), -rate * 0.2);
        }
    }

    #[test]
    fn current_codex_prices_include_cached_input_in_threshold() {
        let book = PriceBook::builtin();
        for (model, scale) in [
            ("gpt-6.2-sol", 1.),
            ("gpt-6.2-astra", 4.),
            ("gpt-6.3-astra", 4.),
        ] {
            close(
                book.cost(&codex(model, 272_000, 200_000, 100)),
                scale * 0.165,
            );
            let mut e = codex(model, 272_001, 200_000, 100);
            close(book.cost(&e), scale * 0.329504);
            e.usage.cache_write_5m = 1;
            assert_eq!(book.cost(&e), None);
            e.usage.cache_write_5m = 0;
            e.fast = true;
            close(book.cost(&e), scale * 0.659008);
            e.unknown_tier = true;
            assert_eq!(book.cost(&e), None);
        }
        assert_eq!(book.cost(&codex("gpt-6.3-sol", 100, 0, 1)), None);
    }

    #[test]
    fn builtin_contains_every_model() {
        let book = PriceBook::builtin();
        for id in [
            "claude-fable-5-2",
            "claude-mythos-5-2",
            "claude-fable-5-1",
            "claude-mythos-5-1",
            "claude-fable-5",
            "claude-mythos-5",
            "claude-opus-5-6",
            "claude-sonnet-5-6",
            "claude-opus-5-5",
            "claude-opus-5",
            "claude-opus-4-8",
            "claude-opus-4-7",
            "claude-opus-4-6",
            "claude-opus-4-5",
            "claude-opus-4-1",
            "claude-opus-4",
            "claude-sonnet-5-5",
            "claude-sonnet-5",
            "claude-sonnet-4-6",
            "claude-sonnet-4-5",
            "claude-sonnet-4",
            "claude-haiku-5-5",
            "claude-haiku-4-5",
            "gpt-6.3-astra",
            "gpt-6.2-astra",
            "gpt-6.2-sol",
            "gpt-6-astra",
            "gpt-6.1-sol",
            "gpt-6.1-terra",
            "gpt-6-luna",
            "gpt-6-sol",
        ] {
            assert!(book.models.contains_key(id), "missing {id}");
        }
        assert_eq!(book.models.len(), 31);
    }

    #[test]
    fn load_missing_path_is_builtin() {
        let dir = std::env::temp_dir().join("agentpulse-cost-missing");
        let book = PriceBook::load(&dir.join("nope.toml")).unwrap();
        assert_eq!(book.models.len(), 31);
    }

    const ONE_MODEL: &str = r#"
fast_multiplier = 3.0
us_inference_multiplier = 1.0
[[model]]
id = "x"
input = 1.0
output = 1.0
cache_write_5m = 1.0
cache_write_1h = 1.0
cache_read = 1.0
"#;

    #[test]
    fn load_file_replaces_table() {
        let dir = std::env::temp_dir().join(format!("agentpulse-cost-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("p.toml");
        std::fs::write(&path, ONE_MODEL).unwrap();
        let book = PriceBook::load(&path).unwrap();
        close(book.cost(&ev("x", input(1_000_000))), 1.0);
        assert_eq!(book.cost(&ev("claude-sonnet-5-5", input(1))), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn invalid_toml_is_an_error() {
        assert!(PriceBook::from_toml("this is = = not toml").is_err());
        assert!(PriceBook::from_toml("fast_multiplier = 2.0").is_err());
    }
}
