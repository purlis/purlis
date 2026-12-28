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
    About, Build, Channel, Device, Fact, Host, Milestone, Os, Terms, UsageData,
};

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
                },
            }),
            do_not_track: false,
            // Counts up, so each ID in the recorded bytes is told from the others.
            random: Box::new(move || Ok(u128::from(dealt.fetch_add(1, Ordering::SeqCst) + 1))),
        }
    }

    pub fn device(&self) -> UsageData {
        UsageData::at(self.dir(), self.host())
    }

    /// Looks every quarter hour from `from` for `length`, and answers how many sends
    /// it made.
    pub fn run(&self, device: &UsageData, from: Timestamp, length: SignedDuration) -> usize {
        let before = self.recording.received().len();
        let mut now = from;
        while now < from + length {
            device.send_due(&*self.recording, now).expect("a look");
            now += SignedDuration::from_mins(15);
        }
        self.recording.received().len() - before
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
