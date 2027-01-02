// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A device under test: a folder of its own, randomness that counts, and the recording stand-in
//! in the recipient's place.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use jiff::{SignedDuration, Timestamp};
use purlis_usage_data::recording::Recording;
use purlis_usage_data::{
    About, Build, Channel, Device, FILE, Fact, Host, LOOK_EVERY, Milestone, Os, Terms, UsageData,
};
use serde_json::Value;

pub const ANSWERED: Fact = Fact::milestone(Milestone::FirstChatAnswered);

pub const TERMS: Terms = Terms {
    company: "Example Company",
    recipient: "a recording",
    notice: 1,
};

pub fn at(said: &str) -> Timestamp {
    said.parse().expect("a time")
}

pub fn hours(n: i64) -> SignedDuration {
    SignedDuration::from_hours(n)
}

pub fn days(n: i64) -> SignedDuration {
    hours(24 * n)
}

pub fn minutes(n: i64) -> SignedDuration {
    SignedDuration::from_mins(n)
}

pub struct Rig {
    pub home: tempfile::TempDir,
    pub recording: Arc<Recording>,
    dealt: Arc<AtomicU64>,
}

impl Rig {
    pub fn new() -> Rig {
        Rig {
            home: tempfile::tempdir().expect("a folder"),
            recording: Arc::new(Recording::new(TERMS)),
            dealt: Arc::new(AtomicU64::new(0)),
        }
    }

    pub fn dir(&self) -> &Path {
        self.home.path()
    }

    /// The host as the app hands it over: a stable build on macOS, with a recipient.
    pub fn host(&self) -> Host {
        let dealt = Arc::clone(&self.dealt);
        Host {
            build: Some(Build {
                recipient: self.recording.clone(),
                about: About {
                    version: "0.5.2".parse().expect("a version"),
                    channel: Channel::Stable,
                    os: Os::Macos,
                    os_version: Some(26),
                    device: Device::Computer,
                    internal: false,
                },
            }),
            do_not_track: false,
            // Counts up, so each ID in the recorded bytes is told from the others.
            random: Box::new(move || Ok(u128::from(dealt.fetch_add(1, Ordering::SeqCst) + 1))),
        }
    }

    /// The host as the iPhone app hands it over.
    pub fn phone(&self) -> Host {
        let mut host = self.host();
        let about = &mut host.build.as_mut().expect("a build").about;
        about.os = Os::Ios;
        about.device = Device::Phone;
        host
    }

    pub fn device(&self) -> UsageData {
        UsageData::at(self.dir(), self.host())
    }

    /// Looks as often as purlis does, from `from` for `length`, and answers how many sends
    /// it made.
    pub fn run(&self, device: &UsageData, from: Timestamp, length: SignedDuration) -> usize {
        let before = self.recording.received().len();
        let mut now = from;
        while now < from + length {
            device.send_due(&*self.recording, now).expect("a look");
            now += LOOK_EVERY;
        }
        self.recording.received().len() - before
    }

    /// Forgets what was told once, so the same fact can happen again: it stands for any second
    /// fact.
    pub fn forget_what_was_told(&self) {
        self.edit(FILE, |kept| kept["once"] = Value::Array(Vec::new()));
    }

    /// Changes `file` on the disk, as another build of purlis would.
    pub fn edit(&self, file: &str, change: impl FnOnce(&mut Value)) {
        let mut held = self.json(file);
        change(&mut held);
        std::fs::write(self.dir().join(file), held.to_string()).expect("written");
    }

    pub fn json(&self, file: &str) -> Value {
        let text = std::fs::read_to_string(self.dir().join(file)).expect("the file");
        serde_json::from_str(&text).expect("JSON")
    }

    /// Every file under the device's folder, as text.
    pub fn on_disk(&self) -> String {
        let mut all = String::new();
        for entry in std::fs::read_dir(self.dir()).expect("the folder") {
            let path = entry.expect("an entry").path();
            all.push_str(&std::fs::read_to_string(path).expect("text"));
        }
        all
    }
}
