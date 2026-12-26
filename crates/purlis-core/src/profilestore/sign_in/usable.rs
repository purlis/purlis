// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Whether a harness's own sign-in file holds a usable sign-in** (#10472, ADR 0095's amendment
//! of 2026-12-26): whether one of the keys the harness signs in by is there and not blank. What a
//! key holds is looked at only to tell blank from not, as the file is parsed: it is never kept,
//! compared, returned or put in an error, and the buffer it was read into is cleared.

use std::io::Read as _;
use std::path::Path;

use serde::de::{DeserializeSeed, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use zeroize::Zeroizing;

/// The most of a sign-in file that is read. One is a few kilobytes; a longer one is not judged.
const LONGEST: usize = 1 << 20;

/// Whether the file at `path` was read whole and none of `tokens` is in it, there and not blank.
/// `false` for one that is no regular file, could not be read or is longer than [`LONGEST`].
pub(super) fn holds_none(path: &Path, tokens: &[&[&str]]) -> bool {
    let Some(file) = crate::sandbox::arrived::open_regular(path) else {
        return false;
    };
    // Room for all that is read from the start, so it never grows and leaves a copy behind.
    let mut words = Zeroizing::new(Vec::with_capacity(LONGEST + 1));
    let read = file.take(LONGEST as u64 + 1).read_to_end(&mut words);
    if read.is_err() || words.len() > LONGEST {
        return false;
    }
    let mut json = serde_json::Deserializer::from_slice(&words);
    let usable = AnyOf(tokens.to_vec())
        .deserialize(&mut json)
        .and_then(|usable| json.end().map(|()| usable));
    // What does not parse, its harness cannot sign in by either.
    !usable.unwrap_or(false)
}

/// Whether a value holds a string that is not blank at the end of any of these runs of keys.
struct AnyOf<'t>(Vec<&'t [&'t str]>);

impl<'de> DeserializeSeed<'de> for AnyOf<'_> {
    type Value = bool;

    fn deserialize<D: Deserializer<'de>>(self, from: D) -> Result<bool, D::Error> {
        from.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for AnyOf<'_> {
    type Value = bool;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a sign-in file")
    }

    fn visit_str<E>(self, held: &str) -> Result<bool, E> {
        Ok(self.0.iter().any(|keys| keys.is_empty()) && !held.trim().is_empty())
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<bool, A::Error> {
        let mut usable = false;
        while let Some(key) = map.next_key::<String>()? {
            let under: Vec<_> = self
                .0
                .iter()
                .filter_map(|keys| keys.split_first())
                .filter(|(first, _)| **first == key)
                .map(|(_, rest)| rest)
                .collect();
            if under.is_empty() {
                map.next_value::<IgnoredAny>()?;
            } else {
                usable |= map.next_value_seed(AnyOf(under))?;
            }
        }
        Ok(usable)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<bool, A::Error> {
        while seq.next_element::<IgnoredAny>()?.is_some() {}
        Ok(false)
    }

    fn visit_unit<E>(self) -> Result<bool, E> {
        Ok(false)
    }

    fn visit_bool<E>(self, _: bool) -> Result<bool, E> {
        Ok(false)
    }

    fn visit_i64<E>(self, _: i64) -> Result<bool, E> {
        Ok(false)
    }

    fn visit_u64<E>(self, _: u64) -> Result<bool, E> {
        Ok(false)
    }

    fn visit_f64<E>(self, _: f64) -> Result<bool, E> {
        Ok(false)
    }
}
