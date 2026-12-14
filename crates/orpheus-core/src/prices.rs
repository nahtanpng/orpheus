//! List prices of the models, to estimate what a task cost. Standard tier, USD per
//! million tokens, as published by Anthropic and OpenAI in December 2026.
//! Faster or regional tiers are not taken into account.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::spend::Tokens;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Price {
    pub input: f64,
    pub output: f64,
    #[serde(default)]
    pub cache_read: f64,
    /// Five minute cache writes. One hour writes cost twice the input.
    #[serde(default)]
    pub cache_write: f64,
}

/// Marks the tokens of a request long enough to be charged at another price.
pub const LONG: &str = "+long";

/// Prompt size above which a request to this model costs more.
pub fn long_over(model: &str) -> Option<u64> {
    if model.starts_with("claude-haiku-5-5") {
        Some(100_000)
    } else if model.starts_with("gpt-") {
        Some(272_000)
    } else {
        None
    }
}

const fn p(input: f64, output: f64, cache_read: f64, cache_write: f64) -> Price {
    Price {
        input,
        output,
        cache_read,
        cache_write,
    }
}

/// OpenAI's cache writes don't show up in Codex's counts.
const BUILT_IN: &[(&str, Price)] = &[
    ("claude-fable-5-2", p(8.0, 40.0, 0.2, 10.0)),
    ("claude-fable-5-1", p(10.0, 50.0, 0.25, 12.5)),
    ("claude-fable-5", p(10.0, 50.0, 1.0, 12.5)),
    ("claude-mythos-5-2", p(8.0, 40.0, 0.2, 10.0)),
    ("claude-mythos-5-1", p(10.0, 50.0, 0.25, 12.5)),
    ("claude-mythos-5", p(10.0, 50.0, 1.0, 12.5)),
    ("claude-opus-5-5", p(4.0, 20.0, 0.2, 5.0)),
    ("claude-opus-5", p(5.0, 25.0, 0.5, 6.25)),
    ("claude-opus-4-8", p(5.0, 25.0, 0.5, 6.25)),
    ("claude-opus-4-7", p(5.0, 25.0, 0.5, 6.25)),
    ("claude-opus-4-6", p(5.0, 25.0, 0.5, 6.25)),
    ("claude-opus-4-5", p(5.0, 25.0, 0.5, 6.25)),
    ("claude-opus-4-1", p(15.0, 75.0, 1.5, 18.75)),
    ("claude-opus-4", p(15.0, 75.0, 1.5, 18.75)),
    ("claude-sonnet-5-5", p(2.0, 10.0, 0.1, 2.5)),
    ("claude-sonnet-5", p(2.0, 10.0, 0.2, 2.5)),
    ("claude-sonnet-4-6", p(3.0, 15.0, 0.3, 3.75)),
    ("claude-sonnet-4-5", p(3.0, 15.0, 0.3, 3.75)),
    ("claude-sonnet-4", p(3.0, 15.0, 0.3, 3.75)),
    ("claude-haiku-5-5", p(0.1, 0.5, 0.01, 0.125)),
    ("claude-haiku-5-5+long", p(0.5, 2.5, 0.05, 0.625)),
    ("claude-haiku-4-5", p(1.0, 5.0, 0.1, 1.25)),
    ("gpt-6.3-astra", p(8.0, 40.0, 0.4, 0.0)),
    ("gpt-6.3-astra+long", p(16.0, 60.0, 0.8, 0.0)),
    ("gpt-6.2-astra", p(8.0, 40.0, 0.4, 0.0)),
    ("gpt-6.2-astra+long", p(16.0, 60.0, 0.8, 0.0)),
    ("gpt-6.2-sol", p(2.0, 10.0, 0.1, 0.0)),
    ("gpt-6.2-sol+long", p(4.0, 15.0, 0.2, 0.0)),
    ("gpt-6.1-sol", p(2.0, 10.0, 0.1, 0.0)),
    ("gpt-6.1-sol+long", p(4.0, 15.0, 0.2, 0.0)),
    ("gpt-6.1-terra", p(1.0, 5.0, 0.05, 0.0)),
    ("gpt-6.1-terra+long", p(2.0, 7.5, 0.1, 0.0)),
    ("gpt-6-astra", p(10.0, 50.0, 1.0, 0.0)),
    ("gpt-6-astra+long", p(20.0, 75.0, 2.0, 0.0)),
    ("gpt-6-sol", p(2.0, 10.0, 0.2, 0.0)),
    ("gpt-6-sol+long", p(4.0, 15.0, 0.4, 0.0)),
    ("gpt-6-luna", p(0.1, 0.5, 0.01, 0.0)),
    ("gpt-6-luna+long", p(0.2, 0.75, 0.02, 0.0)),
    ("gpt-5.6-sol", p(5.0, 30.0, 0.5, 0.0)),
    ("gpt-5.6-sol+long", p(10.0, 45.0, 1.0, 0.0)),
    ("gpt-5.6-terra", p(2.0, 12.0, 0.2, 0.0)),
    ("gpt-5.6-terra+long", p(4.0, 18.0, 0.4, 0.0)),
    ("gpt-5.6-luna", p(0.2, 1.2, 0.02, 0.0)),
    ("gpt-5.6-luna+long", p(0.4, 1.8, 0.04, 0.0)),
    ("gpt-5.5", p(5.0, 30.0, 0.5, 0.0)),
    ("gpt-5.5+long", p(10.0, 45.0, 1.0, 0.0)),
    ("gpt-5.4", p(2.5, 15.0, 0.25, 0.0)),
    ("gpt-5.4+long", p(5.0, 22.5, 0.5, 0.0)),
    ("gpt-5.4-mini", p(0.75, 4.5, 0.075, 0.0)),
    ("gpt-5.4-nano", p(0.2, 1.25, 0.02, 0.0)),
    ("gpt-5.3-codex", p(1.75, 14.0, 0.175, 0.0)),
    ("gpt-5.2", p(1.75, 14.0, 0.175, 0.0)),
    ("gpt-5.1", p(1.25, 10.0, 0.125, 0.0)),
];

pub fn built_in() -> BTreeMap<String, Price> {
    BUILT_IN.iter().map(|(m, p)| (m.to_string(), *p)).collect()
}

/// The name without the date or window size a release adds to it.
fn family(model: &str) -> &str {
    let model = model.split('[').next().unwrap_or_default();
    match model.rsplit_once('-') {
        Some((name, date)) if date.len() == 8 && date.bytes().all(|b| b.is_ascii_digit()) => name,
        _ => model,
    }
}

/// The user's prices come first. A model without a long price keeps the regular one.
pub fn find(user: &BTreeMap<String, Price>, key: &str) -> Option<Price> {
    let (model, long) = match key.strip_suffix(LONG) {
        Some(model) => (model, true),
        None => (key, false),
    };
    let look = |name: String| {
        user.get(&name)
            .copied()
            .or_else(|| BUILT_IN.iter().find(|(m, _)| *m == name).map(|(_, p)| *p))
    };
    let names = [model, family(model)];
    long.then(|| names.iter().find_map(|n| look(format!("{n}{LONG}"))))
        .flatten()
        .or_else(|| names.iter().find_map(|n| look(n.to_string())))
}

pub fn cost(price: Price, t: &Tokens) -> f64 {
    let millions = t.input as f64 * price.input
        + t.output as f64 * price.output
        + t.cache_read as f64 * price.cache_read
        + t.cache_write as f64 * price.cache_write
        + t.cache_write_1h as f64 * price.input * 2.0;
    millions / 1_000_000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_dated_and_long_models_but_does_not_guess() {
        let none = BTreeMap::new();
        let input = |m| find(&none, m).map(|p| p.input);
        assert_eq!(input("claude-haiku-4-5-20251001"), Some(1.0));
        assert_eq!(input("claude-opus-5-5[1m]"), Some(4.0));
        assert_eq!(input("claude-haiku-5-5+long"), Some(0.5));
        assert_eq!(input("gpt-5.4-mini+long"), Some(0.75));
        assert_eq!(input("claude-opus-5-9"), None);

        let user = BTreeMap::from([("claude-opus-5-9".to_string(), p(7.0, 1.0, 0.0, 0.0))]);
        assert_eq!(find(&user, "claude-opus-5-9").unwrap().input, 7.0);
    }

    #[test]
    fn charges_each_kind_of_token() {
        let tokens = Tokens {
            input: 1_000_000,
            output: 1_000_000,
            cache_read: 1_000_000,
            cache_write: 1_000_000,
            cache_write_1h: 1_000_000,
        };
        assert_eq!(cost(p(1.0, 10.0, 100.0, 1000.0), &tokens), 1113.0);
    }
}
