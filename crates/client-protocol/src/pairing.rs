// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a phone and its home say to each other as they pair** (#9760, ADR 0136 §4): the text of
//! the QR code, the phone's introduction, and what the home answers it. All but the code crosses
//! inside the pairing handshake, which only a holder of the code completes.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as BASE64;
use serde::{Deserialize, Serialize};

use crate::Unlock;

/// What the text of a QR code opens with. It is no link, so a phone's camera app hands it to no
/// other app.
pub const OPENS_WITH: &str = "PURLIS-PAIR-1:";

/// The most characters of a phone's name a home keeps.
pub const MOST_NAME_CHARS: usize = 64;

/// The longest text read as a QR code's.
const MOST_TEXT_BYTES: usize = 512;

/// **What the QR code holds**: the pairing code, which is one use and two minutes, and where the
/// home is and how to know it. No secret that stays valid is in it.
#[derive(Clone, PartialEq, Eq)]
pub struct Scanned {
    /// The pairing code.
    pub code: [u8; 16],
    /// The home's device id.
    pub home: String,
    /// The home's public link key.
    pub key: [u8; 32],
    /// The address the route listens on.
    pub address: std::net::IpAddr,
    pub port: u16,
}

impl Scanned {
    /// The text the window draws as a QR code.
    pub fn text(&self) -> String {
        format!(
            "{OPENS_WITH}{};{};{};{};{}",
            BASE64.encode(self.code),
            self.home,
            BASE64.encode(self.key),
            self.address,
            self.port
        )
    }

    /// What `text` holds, or none where it is not a code of this version, whole.
    pub fn read(text: &str) -> Option<Self> {
        if text.len() > MOST_TEXT_BYTES {
            return None;
        }
        let fields: Vec<&str> = text.strip_prefix(OPENS_WITH)?.split(';').collect();
        let [code, home, key, address, port] = fields.as_slice() else {
            return None;
        };
        let named = !home.is_empty() && home.bytes().all(|one| one.is_ascii_alphanumeric());
        named.then_some(Self {
            code: BASE64.decode(code).ok()?.try_into().ok()?,
            home: (*home).to_owned(),
            key: BASE64.decode(key).ok()?.try_into().ok()?,
            address: address.parse().ok()?,
            port: port.parse().ok().filter(|port| *port != 0)?,
        })
    }
}

/// Says that it is a scanned code, never which.
impl std::fmt::Debug for Scanned {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Scanned(..)")
    }
}

/// **What a phone says of itself, once**, as its first sealed words: the two keys its secure
/// hardware made for this home, each with its own signature over the handshake, in lowercase hex.
/// Its link key is the one the handshake proved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Introduction {
    pub device_key: String,
    /// The device key's signature over [`crate::signed::pairing_device_bytes`].
    pub device_signature: String,
    pub signing_key: String,
    /// The signing key's signature over [`crate::signed::pairing_signing_bytes`], which needed the
    /// phone's unlock.
    pub signing_signature: String,
    /// The name the phone gives itself, such as *Sam's iPhone*.
    pub name: String,
    /// The app's version.
    pub app: String,
    /// What the signing key is (1.10). None from an app before approval keys, which a home that
    /// knows the kinds refuses.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approves: Option<BringsKey>,
    /// The phone this one was, where it pairs again (1.10).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replaces: Option<Replaces>,
}

/// **What a phone that pairs brings to approve with** (1.10, ADR 0136 as amended 2026-12-26).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BringsKey {
    /// [`Introduction::signing_key`] is an approval key, which takes this unlock.
    ApprovalKey { unlock: Unlock },
    /// None: the phone is reading only. Its signing key and that key's signature are empty.
    Nothing {},
}

/// **The device id a phone had before it pairs again**, signed by the device key it had then, so
/// its new record takes the old one's place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Replaces {
    pub device: String,
    /// The old device key's signature over [`crate::signed::replaces_bytes`].
    pub signature: String,
}

/// What the home answers a phone that pairs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "says", rename_all = "snake_case")]
pub enum HomeSays {
    /// The introduction was right, and the person is to type the phone's number on the computer.
    /// The phone shows the number only now.
    Waiting {},
    /// The phone is paired, as the device `device`: it links as a phone from now on. `service`
    /// and `host` are the Bonjour names it finds its home by once the address has changed.
    Paired {
        device: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        service: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        host: Option<String>,
    },
    /// It is not paired, and why, for the phone to show.
    NotPaired { why: String },
}

/// **`name` as the home keeps it**: one line of at most [`MOST_NAME_CHARS`], with what a reader
/// would not see in it taken out by `unhidden`, which the home's binary brings. A name with nothing
/// left is *Phone*.
pub fn name_kept(name: &str, unhidden: impl Fn(&str) -> String) -> String {
    line_kept(name, unhidden).unwrap_or_else(|| "Phone".to_owned())
}

/// **`name` kept as [`name_kept`] keeps it, or none where nothing a reader would see is left**:
/// for a name with nothing to stand in for it, as the computer's own (#10130).
pub fn line_kept(name: &str, unhidden: impl Fn(&str) -> String) -> Option<String> {
    // A line break is a space here, so it is taken as one before what is hidden goes.
    let one_line: String = name
        .chars()
        .map(|one| if one.is_whitespace() { ' ' } else { one })
        .collect();
    let shown: String = unhidden(&one_line)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(MOST_NAME_CHARS)
        .collect();
    let shown = shown.trim_end();
    (!shown.is_empty()).then(|| shown.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scanned() -> Scanned {
        Scanned {
            code: [7; 16],
            home: "01J9HME0000000000000000000".into(),
            key: [9; 32],
            address: [192, 168, 8, 23].into(),
            port: 47_810,
        }
    }

    #[test]
    fn a_qr_codes_text_reads_back_as_what_it_was_made_of() {
        let text = scanned().text();
        assert!(text.starts_with(OPENS_WITH), "{text}");
        assert!(text.is_ascii());
        assert!(Scanned::read(&text) == Some(scanned()));
    }

    #[test]
    fn a_text_that_is_not_a_whole_code_is_read_as_none() {
        let text = scanned().text();
        for wrong in [
            String::new(),
            "https://example.com/".into(),
            text.replace("PAIR-1", "PAIR-2"),
            format!("{text};more"),
            text.replace("47810", "0"),
            text.replace("192.168.8.23", "a name"),
            text[..text.len() - 30].to_owned(),
        ] {
            assert!(Scanned::read(&wrong).is_none(), "{wrong}");
        }
    }

    #[test]
    fn a_scanned_code_is_never_printed() {
        assert_eq!(format!("{:?}", scanned()), "Scanned(..)");
    }

    #[test]
    fn a_name_is_kept_as_one_short_line_without_what_the_home_takes_out() {
        let kept = |name: &str| name_kept(name, |line| line.replace('\u{202E}', ""));
        assert_eq!(kept("Sam's iPhone"), "Sam's iPhone");
        assert_eq!(kept("Sam\u{202E}'s \niPhone"), "Sam's iPhone");
        assert_eq!(kept("\u{202E}\n "), "Phone");
        assert_eq!(kept(&"x".repeat(200)).chars().count(), MOST_NAME_CHARS);
    }

    #[test]
    fn a_name_of_only_hidden_characters_is_kept_as_none_where_nothing_stands_in() {
        let kept = |name: &str| line_kept(name, |line| line.replace('\u{202E}', ""));
        assert_eq!(kept("\u{202E}\n "), None);
        assert_eq!(kept("Studio\u{202E} Mac").as_deref(), Some("Studio Mac"));
    }

    #[test]
    fn what_the_home_answers_is_one_word_and_its_fields() {
        let said = serde_json::to_string(&HomeSays::Waiting {}).unwrap();
        assert_eq!(said, r#"{"says":"waiting"}"#);
        let paired = HomeSays::Paired {
            device: "01JB".into(),
            service: None,
            host: None,
        };
        let said = serde_json::to_string(&paired).unwrap();
        assert_eq!(said, r#"{"says":"paired","device":"01JB"}"#);
        assert_eq!(serde_json::from_str::<HomeSays>(&said).unwrap(), paired);
    }
}
