// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The core's half of a key's way to the screen, from its span**: a `tracing` [`Layer`] that
//! reads the app's `key` spans and nothing else, and keeps the times of the newest [`MOST`] in
//! memory. A typing line of the slow log ([`super::Slow::Typing`]) is written with them.
//!
//! The app opens one span for each key a pane sends (`key{entry_ms}`): `entry_ms` is what the
//! window's command did before the key joined its chat's lane, `lane_ms` its wait there, and
//! `host_ms` the session host's answer to it.
//!
//! **Never a key** (ADR 0075). The layer reads those three numbers by name and nothing else, so
//! nothing a span could carry besides them is kept.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, OnceLock};

use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing_subscriber::layer::Context;
use tracing_subscriber::registry::LookupSpan;

use super::Hop;

/// The span's name: what the app opens for each key.
pub const SPAN: &str = "key";

/// How many keys are kept, the newest: more than a person types between two typing lines.
pub const MOST: usize = 512;

/// What each of a key's three times is called in a typing line, in the order it passes them.
pub const HOPS: [&str; 3] = ["core entry", "core lane", "core host"];

/// One key's times: when it was heard of last, in milliseconds since 1970, and its [`HOPS`].
#[derive(Debug, Clone, Copy)]
struct Key {
    at: u64,
    took: [u32; 3],
}

type Clock = Arc<dyn Fn() -> u64 + Send + Sync>;

/// **The layer that reads the `key` spans** ([module docs](self)).
#[derive(Clone)]
pub struct KeySpans {
    keys: Arc<Mutex<VecDeque<Key>>>,
    now: Clock,
}

impl KeySpans {
    /// A layer that reads the time from `now`.
    pub fn reading(now: impl Fn() -> u64 + Send + Sync + 'static) -> Self {
        KeySpans {
            keys: Arc::default(),
            now: Arc::new(now),
        }
    }

    /// **The core's hops of the keys sent since `since`** (milliseconds since 1970), or none
    /// where no key was.
    pub fn since(&self, since: u64) -> Vec<Hop> {
        let keys: Vec<Key> = lock(&self.keys)
            .iter()
            .filter(|key| key.at >= since)
            .copied()
            .collect();
        if keys.is_empty() {
            return Vec::new();
        }
        HOPS.iter()
            .enumerate()
            .map(|(hop, name)| {
                let mut took: Vec<u32> = keys.iter().map(|key| key.took[hop]).collect();
                took.sort_unstable();
                Hop {
                    name: (*name).to_owned(),
                    n: u32::try_from(took.len()).unwrap_or(u32::MAX),
                    p50_ms: percentile(&took, 50),
                    p99_ms: percentile(&took, 99),
                }
            })
            .collect()
    }
}

/// The smallest of `sorted` that `percent` % of them are no larger than (the nearest rank), or 0
/// of none.
pub fn percentile(sorted: &[u32], percent: usize) -> u32 {
    let rank = (sorted.len() * percent).div_ceil(100);
    sorted.get(rank.saturating_sub(1)).copied().unwrap_or(0)
}

/// The layer the app's log installs. A second call hands back the same one.
pub fn installed() -> KeySpans {
    INSTALLED
        .get_or_init(|| KeySpans::reading(super::now_ms))
        .clone()
}

static INSTALLED: OnceLock<KeySpans> = OnceLock::new();

/// [`KeySpans::since`] of the layer [`installed`] made, or none before it has.
pub fn since(since: u64) -> Vec<Hop> {
    INSTALLED
        .get()
        .map(|layer| layer.since(since))
        .unwrap_or_default()
}

/// The three fields the layer reads of a `key` span, as they were recorded.
#[derive(Debug, Default)]
struct Fields([Option<u32>; 3]);

impl Visit for Fields {
    fn record_u64(&mut self, field: &Field, value: u64) {
        let hop = match field.name() {
            "entry_ms" => 0,
            "lane_ms" => 1,
            "host_ms" => 2,
            _ => return,
        };
        self.0[hop] = Some(u32::try_from(value).unwrap_or(u32::MAX));
    }

    // Every other field is passed over.
    fn record_debug(&mut self, _field: &Field, _value: &dyn std::fmt::Debug) {}
}

impl<S> tracing_subscriber::Layer<S> for KeySpans
where
    S: tracing::Subscriber + for<'a> LookupSpan<'a>,
{
    fn on_new_span(&self, attrs: &Attributes<'_>, id: &Id, ctx: Context<'_, S>) {
        if attrs.metadata().name() != SPAN {
            return;
        }
        let Some(span) = ctx.span(id) else {
            return;
        };
        let mut fields = Fields::default();
        attrs.record(&mut fields);
        span.extensions_mut().insert(fields);
    }

    fn on_record(&self, id: &Id, values: &Record<'_>, ctx: Context<'_, S>) {
        let Some(span) = ctx.span(id) else {
            return;
        };
        if let Some(fields) = span.extensions_mut().get_mut::<Fields>() {
            values.record(fields);
        }
    }

    fn on_close(&self, id: Id, ctx: Context<'_, S>) {
        let Some(span) = ctx.span(&id) else {
            return;
        };
        let Some(Fields([Some(entry), Some(lane), Some(host)])) =
            span.extensions_mut().remove::<Fields>()
        else {
            // Another span, or a key never sent: dropped behind one refused, or held for a
            // hibernated chat.
            return;
        };
        let mut keys = lock(&self.keys);
        if keys.len() == MOST {
            keys.pop_front();
        }
        keys.push_back(Key {
            at: (self.now)(),
            took: [entry, lane, host],
        });
    }
}

fn lock<T>(held: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    held.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU64, Ordering};

    use tracing_subscriber::layer::SubscriberExt;

    use super::*;

    /// `f`, with `layer` the only one listening.
    fn listening(layer: &KeySpans, f: impl FnOnce()) {
        let subscriber = tracing_subscriber::registry().with(layer.clone());
        tracing::subscriber::with_default(subscriber, f);
    }

    /// One key that took these times, recorded as the app records it.
    fn key(entry: u64, lane: u64, host: u64) {
        let span = tracing::info_span!(
            "key",
            entry_ms = entry,
            lane_ms = tracing::field::Empty,
            host_ms = tracing::field::Empty,
        );
        span.record("lane_ms", lane);
        span.record("host_ms", host);
    }

    fn hop(name: &str, n: u32, p50_ms: u32, p99_ms: u32) -> Hop {
        Hop {
            name: name.into(),
            n,
            p50_ms,
            p99_ms,
        }
    }

    #[test]
    fn a_percentile_is_the_nearest_rank() {
        let hundred: Vec<u32> = (1..=100).collect();
        assert_eq!(percentile(&hundred, 50), 50);
        assert_eq!(percentile(&hundred, 99), 99);
        assert_eq!(percentile(&[7, 8, 9], 50), 8);
        assert_eq!(percentile(&[7, 8, 9], 99), 9);
        assert_eq!(percentile(&[7], 50), 7);
        assert_eq!(percentile(&[], 99), 0);
    }

    #[test]
    fn each_hop_of_the_keys_sent_is_told_with_its_own_percentiles() {
        let layer = KeySpans::reading(|| 10);
        listening(&layer, || {
            key(0, 1, 5);
            key(300, 2, 6);
            key(1, 40, 7);
        });
        assert_eq!(
            layer.since(0),
            [
                hop("core entry", 3, 1, 300),
                hop("core lane", 3, 2, 40),
                hop("core host", 3, 6, 7),
            ]
        );
    }

    #[test]
    fn keys_sent_before_the_time_asked_from_are_left_out() {
        let clock = Arc::new(AtomicU64::new(100));
        let layer = KeySpans::reading({
            let clock = Arc::clone(&clock);
            move || clock.load(Ordering::SeqCst)
        });
        listening(&layer, || {
            key(900, 900, 900);
            clock.store(200, Ordering::SeqCst);
            key(1, 2, 3);
        });
        assert_eq!(layer.since(200)[0], hop("core entry", 1, 1, 1));
        assert_eq!(layer.since(201), []);
    }

    #[test]
    fn a_key_never_sent_and_a_span_of_another_name_are_not_counted() {
        let layer = KeySpans::reading(|| 10);
        listening(&layer, || {
            drop(tracing::info_span!(
                "key",
                entry_ms = 5_u64,
                lane_ms = 5_u64
            ));
            drop(tracing::info_span!(
                "answer",
                entry_ms = 5_u64,
                lane_ms = 5_u64,
                host_ms = 5_u64
            ));
        });
        assert_eq!(layer.since(0), []);
    }

    #[test]
    fn only_the_newest_keys_are_kept() {
        let layer = KeySpans::reading(|| 10);
        listening(&layer, || {
            key(9_000, 0, 0);
            for _ in 0..MOST {
                key(1, 0, 0);
            }
        });
        let entry = &layer.since(0)[0];
        assert_eq!((entry.n, entry.p99_ms), (512, 1));
    }
}
