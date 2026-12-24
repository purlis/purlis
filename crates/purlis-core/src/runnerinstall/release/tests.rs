// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::cell::RefCell;
use std::io::Write;

use super::super::tests::Key;
use super::*;

/// A release that serves `signature` and `asset`, and notes what was asked for.
struct Release {
    signature: String,
    asset: Vec<u8>,
    asked: RefCell<Vec<String>>,
}

impl Fetch for Release {
    fn fetch(&self, url: &str, _most: u64, into: &mut dyn Write) -> Result<(), String> {
        self.asked.borrow_mut().push(url.to_owned());
        let body = if url.ends_with(".sig") {
            self.signature.as_bytes()
        } else {
            &self.asset
        };
        into.write_all(body).map_err(|why| why.to_string())
    }
}

const NAME: &str = "purlis-1.4.0-linux-x86_64";

#[test]
fn an_asset_is_read_beside_its_signature_and_verified() {
    let key = Key::new();
    let release = Release {
        signature: key.sign(b"purlis", "1.4.0", NAME),
        asset: b"purlis".to_vec(),
        asked: RefCell::default(),
    };
    let (verified, bytes) = asset(&release, &key.public(), "1.4.0", Target::LinuxX86_64).unwrap();
    assert_eq!(bytes, b"purlis");
    assert_eq!(verified.version(), "1.4.0");
    let url = asset_url("1.4.0", Target::LinuxX86_64);
    assert_eq!(*release.asked.borrow(), [format!("{url}.sig"), url]);
}

#[test]
fn an_asset_changed_on_its_way_is_not_handed_on() {
    let key = Key::new();
    let release = Release {
        signature: key.sign(b"purlis", "1.4.0", NAME),
        asset: b"other".to_vec(),
        asked: RefCell::default(),
    };
    let why = asset(&release, &key.public(), "1.4.0", Target::LinuxX86_64).unwrap_err();
    assert!(why.contains("isn't signed"), "{why}");
}

#[test]
fn the_key_is_the_one_the_app_updates_with() {
    let config: serde_json::Value =
        serde_json::from_str(include_str!("../../../../../app/src-tauri/tauri.conf.json")).unwrap();
    assert_eq!(config["plugins"]["updater"]["pubkey"], PUBLIC_KEY);
}
