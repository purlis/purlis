// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a vault value passes through, wiped as it is let go of** (#3770): the parsed
//! documents a provider takes one value out of, and the pipes a program says one on. A value
//! on its own is held in [`super::Zeroizing`].
//!
//! **What this cannot reach** is a buffer a library makes and drops itself: the JSON parser's
//! scratch space for an escaped string, what it had built when a parse fails, a JSON number's
//! digits, and the pipe's and the platform keychain's own buffers.

use std::io::Read;
use std::ops::{Deref, DerefMut};

use serde_json::{Map, Value};
use zeroize::{Zeroize, Zeroizing};

/// A parsed shape whose strings can be overwritten where they are.
pub trait Wipe {
    fn wipe(&mut self);
}

impl Wipe for Value {
    fn wipe(&mut self) {
        match self {
            Value::String(text) => text.zeroize(),
            Value::Array(items) => items.iter_mut().for_each(Wipe::wipe),
            Value::Object(map) => map.wipe(),
            Value::Null | Value::Bool(_) | Value::Number(_) => {}
        }
    }
}

impl Wipe for Map<String, Value> {
    fn wipe(&mut self) {
        self.values_mut().for_each(Wipe::wipe);
    }
}

/// A document's secrets by name.
impl Wipe for Vec<(String, Value)> {
    fn wipe(&mut self) {
        self.iter_mut().for_each(|(_, value)| value.wipe());
    }
}

/// `T`, wiped as it is dropped. A value taken **out** of it (removed, replaced, cloned) is the
/// taker's to wipe.
#[derive(Default)]
pub struct Wiped<T: Wipe>(pub T);

/// Never what it holds.
impl<T: Wipe> std::fmt::Debug for Wiped<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Wiped(***)")
    }
}

impl<T: Wipe> Deref for Wiped<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T: Wipe> DerefMut for Wiped<T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.0
    }
}

impl<T: Wipe> Drop for Wiped<T> {
    fn drop(&mut self) {
        self.0.wipe();
    }
}

/// How much [`read_wiped`] takes at a time, and starts out holding.
const CHUNK: usize = 8 * 1024;

/// Everything `from` says until its end, or until it fails, in a buffer wiped as it is
/// dropped, **as is every buffer it outgrew on the way**: `read_to_end` leaves those behind.
pub fn read_wiped(from: impl Read) -> Zeroizing<Vec<u8>> {
    let mut held = Zeroizing::new(Vec::with_capacity(CHUNK));
    // What it said before it failed is the answer.
    let _ = read_into(from, &mut held);
    held
}

/// [`read_wiped`] for a reader whose failure is the caller's to say.
pub(crate) fn read_whole_wiped(from: impl Read) -> std::io::Result<Zeroizing<Vec<u8>>> {
    let mut held = Zeroizing::new(Vec::with_capacity(CHUNK));
    read_into(from, &mut held)?;
    Ok(held)
}

fn read_into(mut from: impl Read, held: &mut Zeroizing<Vec<u8>>) -> std::io::Result<()> {
    let mut chunk = Zeroizing::new([0u8; CHUNK]);
    loop {
        match from.read(chunk.as_mut()) {
            Ok(0) => return Ok(()),
            Ok(n) => {
                if held.len() + n > held.capacity() {
                    let mut bigger = Zeroizing::new(Vec::with_capacity((held.len() + n) * 2));
                    bigger.extend_from_slice(held);
                    *held = bigger;
                }
                held.extend_from_slice(&chunk[..n]);
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn wiping_a_document_empties_every_string_in_it_however_deep() {
        let mut doc = json!({"A": "one", "B": {"fields": [{"value": "two"}, "three"]}});
        doc.wipe();
        assert_eq!(doc, json!({"A": "", "B": {"fields": [{"value": ""}, ""]}}));
    }

    #[test]
    fn wiping_a_documents_fields_empties_their_values_and_keeps_their_names() {
        let mut fields = vec![("A".to_owned(), json!("one"))];
        fields.wipe();
        assert_eq!(fields, [("A".to_owned(), json!(""))]);
    }

    #[test]
    fn a_stream_longer_than_the_buffer_it_starts_in_is_held_whole() {
        let said: Vec<u8> = (0..CHUNK * 5 + 7).map(|i| (i % 251) as u8).collect();
        assert_eq!(*read_wiped(said.as_slice()), said);
    }

    #[test]
    fn a_stream_that_fails_part_way_gives_what_it_said() {
        struct Fails(bool);
        impl Read for Fails {
            fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
                if std::mem::replace(&mut self.0, true) {
                    return Err(std::io::Error::other("gone"));
                }
                into[..3].copy_from_slice(b"abc");
                Ok(3)
            }
        }
        assert_eq!(*read_wiped(Fails(false)), b"abc");
    }

    #[test]
    fn every_read_of_a_value_is_wiped_as_it_is_dropped() {
        use crate::secrets::{Ctx, VaultError, registry::Vault};
        use zeroize::Zeroizing;
        type Reading = fn(&Ctx, &Vault, &str) -> Result<Zeroizing<String>, VaultError>;
        let _: [Reading; 5] = [
            crate::secrets::keyring::get,
            crate::secrets::plain_file::get,
            crate::secrets::reference::get,
            crate::secrets::onepassword::get,
            crate::secrets::cmd::get_value,
        ];
    }
}
