// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Where a chat's start has got to** (#7865 part 2): the step of the step contract under way for
//! the Start the window named as the person pressed Start (`Boxes::start`), which Start chat says
//! in plain words while it waits, with the seconds since Start was pressed, and how much of a
//! large send has gone (#3070). Keyed by that Start, so another start's step is never said of
//! this one. Read from what the steps keep in memory while each runs (`steps::now_for`); a step a
//! runner makes on its own machine is not among them.

/// **The step a Start is on** (#7865), and how much of what it sends has gone where it sends
/// any (#3070).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct StartStep {
    /// Its name in the step contract (`runner_start`).
    pub name: String,
    /// How much of its send has gone, where it is a send.
    pub sent: Option<SentSoFar>,
    /// The seconds until its wait gives up, where it has one (#9928): a send's share of its
    /// pool's Longest code send.
    pub gives_up_secs: Option<u32>,
}

/// **How much of a step's send has gone** (#3070), in whole MiB.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct SentSoFar {
    /// The MiB gone so far.
    pub mib: u32,
    /// The MiB the send carries in all, rounded up.
    pub of_mib: u32,
    /// The KiB it carries in all, rounded down: what says it is large enough to show, as its
    /// bytes do, where its rounded-up MiB would show a send under two MiB (#9928).
    pub of_kib: u32,
    /// Whether every byte of it has gone.
    pub all: bool,
    /// The KiB it moves a second, over the time it has run, once that is known (#9928).
    pub kib_per_second: Option<u32>,
    /// The seconds it needs yet to move the rest, at that rate (#9928).
    pub needs_secs: Option<u32>,
}

/// **The step under way for the Start `start`**, or none: it has not begun one, has ended, or
/// `start` names no Start.
#[tauri::command]
#[specta::specta]
pub fn start_chat_step(start: String) -> Option<StartStep> {
    let start = purlis_session_protocol::steps::StartId::parse(&start)?;
    purlis_session_protocol::steps::now_for(&start).map(step_of)
}

/// **`now` as the window shows it** (#3070, #9928): whole MiB, and its rate and times in whole
/// KiB and seconds.
fn step_of(now: purlis_session_protocol::steps::Now) -> StartStep {
    let whole = |value: u64| u32::try_from(value).unwrap_or(u32::MAX);
    let secs = |took: std::time::Duration| whole(took.as_secs());
    StartStep {
        name: now.name.to_owned(),
        sent: now.moved.map(|(moved, of)| SentSoFar {
            mib: whole(moved >> 20),
            of_mib: whole(of.div_ceil(1 << 20)),
            of_kib: whole(of >> 10),
            all: moved >= of,
            kib_per_second: now.per_second().map(|rate| whole(rate >> 10)),
            needs_secs: now.needs_yet().map(secs),
        }),
        gives_up_secs: now.left.map(secs),
    }
}

#[cfg(test)]
mod tests {
    use purlis_session_protocol::steps::{self, Moved, Name, StartId};

    use super::{SentSoFar, StartStep};

    #[test]
    fn a_start_says_its_own_step_and_never_another_starts() {
        let ours = StartId::mint();
        let theirs = StartId::mint();
        let other = steps::starting(theirs.clone());
        let step = steps::begin(Name::RunnerStart);

        let ours_said = super::start_chat_step(ours.as_str().to_owned());
        let theirs_said = super::start_chat_step(theirs.as_str().to_owned());
        let no_id = super::start_chat_step("build.example.com".to_owned());
        step.done();
        drop(other);

        assert_eq!(ours_said, None, "another start's step is not this one's");
        assert_eq!(
            theirs_said,
            Some(StartStep {
                name: "runner_start".to_owned(),
                sent: None,
                gives_up_secs: None,
            })
        );
        assert_eq!(no_id, None);
    }

    /// **A large send says how much of it has gone, as it goes** (#3070).
    #[test]
    fn a_start_sending_its_code_says_how_much_has_gone() {
        let id = StartId::mint();
        let _start = steps::starting(id.clone());
        let step = steps::begin(Name::CodeSend);
        let moved = Moved::default();
        // Half a MiB past 412: said as 413, and never as all gone at 412.
        step.moving(&moved, (412 << 20) + (1 << 19));
        moved.add(120 << 20);

        let said = super::start_chat_step(id.as_str().to_owned());
        // 412 MiB of 412.5: whole MiB alike, and still not all of it.
        moved.add(292 << 20);
        let nearly = super::start_chat_step(id.as_str().to_owned());
        moved.add(1 << 19);
        let all = super::start_chat_step(id.as_str().to_owned());
        step.done();

        let sent = |said: Option<StartStep>| said.and_then(|step| step.sent);
        assert_eq!(
            sent(nearly),
            Some(SentSoFar {
                mib: 412,
                of_mib: 413,
                of_kib: 422_400,
                all: false,
                kib_per_second: None,
                needs_secs: None,
            })
        );
        assert_eq!(
            sent(all),
            Some(SentSoFar {
                mib: 412,
                of_mib: 413,
                of_kib: 422_400,
                all: true,
                kib_per_second: None,
                needs_secs: None,
            })
        );

        assert_eq!(
            said,
            Some(StartStep {
                name: "code_send".to_owned(),
                sent: Some(SentSoFar {
                    mib: 120,
                    of_mib: 413,
                    of_kib: 422_400,
                    all: false,
                    kib_per_second: None,
                    needs_secs: None,
                }),
                gives_up_secs: None,
            })
        );
    }

    /// **A send says its rate, the time it needs yet and when it gives up** (#9928), in whole KiB
    /// and seconds, so the card reads them as Start chat reads the MiB.
    #[test]
    fn a_send_says_its_rate_the_time_it_needs_and_when_it_gives_up() {
        use std::time::Duration;
        let said = super::step_of(steps::Now {
            name: "code_send",
            moved: Some((120 << 20, 412 << 20)),
            took: Duration::from_secs(60),
            this_try: Some((120 << 20, Duration::from_secs(60))),
            left: Some(Duration::from_millis(540_400)),
        });
        assert_eq!(
            said,
            StartStep {
                name: "code_send".to_owned(),
                sent: Some(SentSoFar {
                    mib: 120,
                    of_mib: 412,
                    of_kib: 421_888,
                    all: false,
                    kib_per_second: Some(2048),
                    needs_secs: Some(146),
                }),
                gives_up_secs: Some(540),
            }
        );
    }
}
