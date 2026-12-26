// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The window's slow moments, written to the slow-answer and stall log (#4725,
//! `purlis_core::slowlog`): what `app/src/slowLog.ts` sends, and reads back for a person's
//! diagnostics (#4774).

use purlis_core::slowlog::{Counted, Hop, Rendered, Slow, Spread, Start, Took, keys};
use serde::{Deserialize, Serialize};

/// One slow moment the window felt, as it sends it. `at` is milliseconds since 1970 by the
/// window's clock, a number because `specta` exports no `u64`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SlowMoment {
    /// An answer to `command` that took `ms`, asked at `at`, while `hot` chats were working.
    Answer {
        command: String,
        ms: u32,
        at: f64,
        hot: u32,
    },
    /// A gap of `ms` between two of the frames of the window labelled `window`, seen at `at`,
    /// while `hot` chats were working, with the tab in front (`front`) and whether a view of a
    /// chat was opening, and what the window's thread did in that frame (felt speed round 4,
    /// H9; #7891): `render_ms`, what React's renders of the measured regions took of the gap,
    /// `terminal_ms`, what the terminals took to parse what they were written (#7899), and the
    /// top five of each, the regions whose renders took longest by their own time
    /// (`react`), the core's events handled, each once (`events`), the calls of their listeners
    /// (`listeners`), the answers handled (`answers`) and what happened that costs a frame
    /// (`marks`), by name and count.
    /// `dark`: the thread answered all through the gap, so the webview withheld its frames (a
    /// locked screen, a display asleep, or a window covered whole that WebKit did not report as
    /// hidden).
    Stall {
        ms: u32,
        at: f64,
        window: String,
        hot: u32,
        front: Option<String>,
        opening: bool,
        dark: bool,
        render_ms: u32,
        terminal_ms: u32,
        react: Vec<StallRendered>,
        events: Vec<StallCounted>,
        listeners: Vec<StallCounted>,
        answers: Vec<StallCounted>,
        marks: Vec<StallCounted>,
    },
    /// The core's main thread ran a ping `ms` after it was asked to at `at`, busy with the
    /// command `running` when the wait was noticed (`crate::mainwatch`). The core writes it; the
    /// window only reads it back.
    CoreStall {
        ms: u32,
        at: f64,
        running: Option<String>,
    },
    /// The command `command`, received on the core's main thread at `at`, held it for `ms`
    /// (`crate::mainwatch`). The core writes it; the window only reads it back.
    CoreCommand { command: String, ms: u32, at: f64 },
    /// A chat's opening that took `ms`, begun at `at`, while `hot` chats were open, the phases
    /// it passed through in the order it ran them (H12), and which start it was (#8408). The
    /// core writes it; the window only reads it back.
    Opening {
        ms: u32,
        at: f64,
        hot: u32,
        phases: Vec<StallTook>,
        #[serde(default)]
        start: OpeningStart,
    },
    /// The window labelled `window` was visible (`visible`) or not at `at`: once as it starts
    /// watching, then at each `visibilitychange` (#7891). On macOS WebKit fires one for a window
    /// minimised or hidden, and, by its occlusion handling, for one covered whole, which is
    /// unverified until checked by hand; what WebKitGTK on Linux reports is not known.
    Visibility {
        at: f64,
        window: String,
        visible: bool,
    },
    /// The core's answer to `command` of class `class`, asked at `at`: `queued_ms` waiting for
    /// a thread, then `work_ms` doing it (#7893). The core writes it; the window only reads it
    /// back.
    AnswerSpan {
        command: String,
        class: String,
        queued_ms: u32,
        work_ms: u32,
        at: f64,
    },
    /// How long the core's answers to each command took from `since` to `at` (#7893). The core
    /// writes it; the window only reads it back.
    AnswerSummary {
        at: f64,
        since: f64,
        commands: Vec<AnswerSpread>,
    },
    /// A chat started on a work item at `at`, `ms` after its Work view was opened: the Work
    /// view's outcome bar (W8, #737). The core adds this build's release as it writes it.
    WorkStart { ms: u32, at: f64 },
    /// `keys` keys typed into chats in the window labelled `window` from `since` to `at`, the
    /// slowest `ms` from the key to the frame its echo was drawn in, `streaming` of them typed
    /// while their chat was already being written to: written while *Time typing* is on, times
    /// and counts alone. `hops`: each step of the way, to which the core adds its own as it
    /// writes the line. The rest is what the window's thread did while the slowest key waited,
    /// as a stall says of its frame.
    Typing {
        ms: u32,
        at: f64,
        since: f64,
        window: String,
        keys: u32,
        streaming: u32,
        hops: Vec<TypingHop>,
        hot: u32,
        front: Option<String>,
        opening: bool,
        render_ms: u32,
        terminal_ms: u32,
        react: Vec<StallRendered>,
        events: Vec<StallCounted>,
        listeners: Vec<StallCounted>,
        answers: Vec<StallCounted>,
        marks: Vec<StallCounted>,
    },
}

/// How long `n` keys took over the step `name` of the way to the screen: the median and 99th
/// percentile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct TypingHop {
    pub name: String,
    pub n: u32,
    pub p50_ms: u32,
    pub p99_ms: u32,
}

impl From<TypingHop> for Hop {
    fn from(
        TypingHop {
            name,
            n,
            p50_ms,
            p99_ms,
        }: TypingHop,
    ) -> Hop {
        Hop {
            name,
            n,
            p50_ms,
            p99_ms,
        }
    }
}

impl From<Hop> for TypingHop {
    fn from(
        Hop {
            name,
            n,
            p50_ms,
            p99_ms,
        }: Hop,
    ) -> TypingHop {
        TypingHop {
            name,
            n,
            p50_ms,
            p99_ms,
        }
    }
}

/// A region of the window React rendered in a stalled frame, by name: `ms` with the regions
/// inside it, `self_ms` its own body's, and `commits`, how many of React's commits in the frame
/// rendered anything inside it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct StallRendered {
    pub name: String,
    pub ms: u32,
    pub self_ms: u32,
    pub commits: u32,
}

/// How long `n` answers to `command` of class `class` took: the median and 99th percentile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct AnswerSpread {
    pub command: String,
    pub class: String,
    pub n: u32,
    pub p50_ms: u32,
    pub p99_ms: u32,
}

/// Which start an opening was (#8408): a new chat's, a put-back's at a launch, or a Retry's.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum OpeningStart {
    #[default]
    New,
    PutBack,
    Retry,
}

impl From<OpeningStart> for Start {
    fn from(start: OpeningStart) -> Start {
        match start {
            OpeningStart::New => Start::New,
            OpeningStart::PutBack => Start::PutBack,
            OpeningStart::Retry => Start::Retry,
        }
    }
}

impl From<Start> for OpeningStart {
    fn from(start: Start) -> OpeningStart {
        match start {
            Start::New => OpeningStart::New,
            Start::PutBack => OpeningStart::PutBack,
            Start::Retry => OpeningStart::Retry,
        }
    }
}

/// A phase of an opening, by name, and how long it took.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct StallTook {
    pub name: String,
    pub ms: u32,
}

/// Something the window handled or did `n` times in a stalled frame, by name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct StallCounted {
    pub name: String,
    pub n: u32,
}

impl From<StallTook> for Took {
    fn from(StallTook { name, ms }: StallTook) -> Took {
        Took { name, ms }
    }
}

impl From<Took> for StallTook {
    fn from(Took { name, ms }: Took) -> StallTook {
        StallTook { name, ms }
    }
}

impl From<StallCounted> for Counted {
    fn from(StallCounted { name, n }: StallCounted) -> Counted {
        Counted { name, n }
    }
}

impl From<Counted> for StallCounted {
    fn from(Counted { name, n }: Counted) -> StallCounted {
        StallCounted { name, n }
    }
}

impl From<StallRendered> for Rendered {
    fn from(
        StallRendered {
            name,
            ms,
            self_ms,
            commits,
        }: StallRendered,
    ) -> Rendered {
        Rendered {
            name,
            ms,
            self_ms,
            commits,
        }
    }
}

impl From<Rendered> for StallRendered {
    fn from(
        Rendered {
            name,
            ms,
            self_ms,
            commits,
        }: Rendered,
    ) -> StallRendered {
        StallRendered {
            name,
            ms,
            self_ms,
            commits,
        }
    }
}

impl From<AnswerSpread> for Spread {
    fn from(
        AnswerSpread {
            command,
            class,
            n,
            p50_ms,
            p99_ms,
        }: AnswerSpread,
    ) -> Spread {
        Spread {
            command,
            class,
            n,
            p50_ms,
            p99_ms,
        }
    }
}

impl From<Spread> for AnswerSpread {
    fn from(
        Spread {
            command,
            class,
            n,
            p50_ms,
            p99_ms,
        }: Spread,
    ) -> AnswerSpread {
        AnswerSpread {
            command,
            class,
            n,
            p50_ms,
            p99_ms,
        }
    }
}

/// Each of `all`, as the other side keeps it.
fn each<A, B: From<A>>(all: Vec<A>) -> Vec<B> {
    all.into_iter().map(B::from).collect()
}

/// Milliseconds since 1970, as the core keeps them: a time before then, or not a number, is 0.
fn at(ms: f64) -> u64 {
    if ms.is_finite() && ms > 0.0 {
        // In range: a wall clock in milliseconds is far below 2^53.
        ms.round() as u64
    } else {
        0
    }
}

impl From<SlowMoment> for Slow {
    fn from(moment: SlowMoment) -> Slow {
        match moment {
            SlowMoment::Answer {
                command,
                ms,
                at: when,
                hot,
            } => Slow::Answer {
                command,
                ms,
                at: at(when),
                hot,
                phases: Vec::new(),
            },
            SlowMoment::Stall {
                ms,
                at: when,
                window,
                hot,
                front,
                opening,
                dark,
                render_ms,
                terminal_ms,
                react,
                events,
                listeners,
                answers,
                marks,
            } => Slow::Stall {
                ms,
                at: at(when),
                window,
                hot,
                front,
                opening,
                dark,
                render_ms,
                terminal_ms,
                react: each(react),
                events: each(events),
                listeners: each(listeners),
                answers: each(answers),
                marks: each(marks),
            },
            SlowMoment::CoreStall {
                ms,
                at: when,
                running,
            } => Slow::CoreStall {
                ms,
                at: at(when),
                running,
            },
            SlowMoment::CoreCommand {
                command,
                ms,
                at: when,
            } => Slow::CoreCommand {
                command,
                ms,
                at: at(when),
            },
            SlowMoment::Opening {
                ms,
                at: when,
                hot,
                phases,
                start,
            } => Slow::Opening {
                ms,
                at: at(when),
                hot,
                phases: each(phases),
                start: start.into(),
            },
            SlowMoment::Visibility {
                at: when,
                window,
                visible,
            } => Slow::Visibility {
                at: at(when),
                window,
                visible,
            },
            SlowMoment::AnswerSpan {
                command,
                class,
                queued_ms,
                work_ms,
                at: when,
            } => Slow::AnswerSpan {
                command,
                class,
                queued_ms,
                work_ms,
                at: at(when),
            },
            SlowMoment::AnswerSummary {
                at: when,
                since,
                commands,
            } => Slow::AnswerSummary {
                at: at(when),
                since: at(since),
                commands: each(commands),
            },
            SlowMoment::WorkStart { ms, at: when } => Slow::WorkStart {
                ms,
                at: at(when),
                release: purlis_core::adopt::app_version().to_owned(),
            },
            SlowMoment::Typing {
                ms,
                at: when,
                since,
                window,
                keys,
                streaming,
                hops,
                hot,
                front,
                opening,
                render_ms,
                terminal_ms,
                react,
                events,
                listeners,
                answers,
                marks,
            } => Slow::Typing {
                ms,
                at: at(when),
                since: at(since),
                window,
                keys,
                streaming,
                hops: each(hops),
                hot,
                front,
                opening,
                render_ms,
                terminal_ms,
                react: each(react),
                events: each(events),
                listeners: each(listeners),
                answers: each(answers),
                marks: each(marks),
            },
        }
    }
}

impl From<Slow> for SlowMoment {
    fn from(slow: Slow) -> SlowMoment {
        // A wall clock in milliseconds is far below 2^53, so it is exact as a number.
        let ms_of = |at: u64| at as f64;
        match slow {
            Slow::Answer {
                command,
                ms,
                at,
                hot,
                ..
            } => SlowMoment::Answer {
                command,
                ms,
                at: ms_of(at),
                hot,
            },
            Slow::Stall {
                ms,
                at,
                window,
                hot,
                front,
                opening,
                dark,
                render_ms,
                terminal_ms,
                react,
                events,
                listeners,
                answers,
                marks,
            } => SlowMoment::Stall {
                ms,
                at: ms_of(at),
                window,
                hot,
                front,
                opening,
                dark,
                render_ms,
                terminal_ms,
                react: each(react),
                events: each(events),
                listeners: each(listeners),
                answers: each(answers),
                marks: each(marks),
            },
            Slow::CoreStall { ms, at, running } => SlowMoment::CoreStall {
                ms,
                at: ms_of(at),
                running,
            },
            Slow::CoreCommand { command, ms, at } => SlowMoment::CoreCommand {
                command,
                ms,
                at: ms_of(at),
            },
            Slow::Opening {
                ms,
                at,
                hot,
                phases,
                start,
            } => SlowMoment::Opening {
                ms,
                at: ms_of(at),
                hot,
                phases: each(phases),
                start: start.into(),
            },
            Slow::Visibility {
                at,
                window,
                visible,
            } => SlowMoment::Visibility {
                at: ms_of(at),
                window,
                visible,
            },
            Slow::AnswerSpan {
                command,
                class,
                queued_ms,
                work_ms,
                at,
            } => SlowMoment::AnswerSpan {
                command,
                class,
                queued_ms,
                work_ms,
                at: ms_of(at),
            },
            Slow::AnswerSummary {
                at,
                since,
                commands,
            } => SlowMoment::AnswerSummary {
                at: ms_of(at),
                since: ms_of(since),
                commands: each(commands),
            },
            Slow::WorkStart { ms, at, .. } => SlowMoment::WorkStart { ms, at: ms_of(at) },
            Slow::Typing {
                ms,
                at,
                since,
                window,
                keys,
                streaming,
                hops,
                hot,
                front,
                opening,
                render_ms,
                terminal_ms,
                react,
                events,
                listeners,
                answers,
                marks,
            } => SlowMoment::Typing {
                ms,
                at: ms_of(at),
                since: ms_of(since),
                window,
                keys,
                streaming,
                hops: each(hops),
                hot,
                front,
                opening,
                render_ms,
                terminal_ms,
                react: each(react),
                events: each(events),
                listeners: each(listeners),
                answers: each(answers),
                marks: each(marks),
            },
        }
    }
}

/// **Hands one slow moment to the log's writer thread**, which writes it: a file is not the
/// window's to wait for, least of all while it is slow (#8319).
#[tauri::command]
#[specta::specta]
pub async fn record_slow(moment: SlowMoment) -> Result<(), String> {
    crate::answer("record_slow", "writing the slow-answer log", move || {
        purlis_core::slowlog::record(&line_of(moment, keys::since)).map_err(|err| err.to_string())
    })
    .await
}

/// The line `moment` is written as: a typing line with the core's half of the same keys, which the
/// window cannot time, as `core` tells it from when the first was typed.
pub(crate) fn line_of(moment: SlowMoment, core: impl FnOnce(u64) -> Vec<Hop>) -> Slow {
    let mut slow = Slow::from(moment);
    if let Slow::Typing { since, hops, .. } = &mut slow {
        hops.extend(core(*since));
    }
    slow
}

/// **The log's recent entries on this machine, newest last**, or none when there is no log
/// (#4774): what a person's diagnostics carry. On a blocking thread, as the write is.
#[tauri::command]
#[specta::specta]
pub async fn slow_log_recent() -> Result<Vec<SlowMoment>, String> {
    crate::answer("slow_log_recent", "reading the slow-answer log", || {
        Ok(purlis_core::slowlog::recent()
            .into_iter()
            .map(SlowMoment::from)
            .collect())
    })
    .await
}

/// **The core's answer summary now** (FS-M1a's histogram), its count started again from now:
/// what `e2e/bench/felt.bench.ts` reads for L17 over its phases alone, taken once at its start to
/// leave its setup out and once at its end (FS-G3, #7896), so it never quits the app inside its
/// session. `None` when no answer closed since the last take. The `e2e` build only.
#[cfg(feature = "e2e")]
#[tauri::command]
#[specta::specta]
pub fn answer_summary_take() -> Option<SlowMoment> {
    purlis_core::slowlog::answers::take_summary().map(SlowMoment::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moment_read_back_from_the_log_is_the_one_the_window_sent() {
        let sent = [
            SlowMoment::Answer {
                command: "plane_sidebar".into(),
                ms: 1_250,
                at: 1_793_000_000_123.0,
                hot: 3,
            },
            SlowMoment::Stall {
                ms: 340,
                at: 1_793_000_000_456.0,
                window: "plane-2".into(),
                hot: 12,
                front: Some("steward 3".into()),
                opening: true,
                dark: false,
                render_ms: 230,
                terminal_ms: 90,
                react: vec![StallRendered {
                    name: "PlaneView".into(),
                    ms: 230,
                    self_ms: 20,
                    commits: 3,
                }],
                events: vec![StallCounted {
                    name: "plane-changed".into(),
                    n: 1,
                }],
                listeners: vec![StallCounted {
                    name: "plane-changed".into(),
                    n: 40,
                }],
                answers: vec![StallCounted {
                    name: "alertsEverywhere".into(),
                    n: 1,
                }],
                marks: vec![StallCounted {
                    name: "pane-mount".into(),
                    n: 2,
                }],
            },
            SlowMoment::CoreStall {
                ms: 1_250,
                at: 1_793_000_000_789.0,
                running: Some("chat_order".into()),
            },
            SlowMoment::CoreCommand {
                command: "send_input".into(),
                ms: 140,
                at: 1_793_000_000_999.0,
            },
            SlowMoment::Opening {
                ms: 4_300,
                at: 1_793_000_001_000.0,
                hot: 12,
                phases: vec![StallTook {
                    name: "branch_cut".into(),
                    ms: 900,
                }],
                start: OpeningStart::PutBack,
            },
            SlowMoment::Visibility {
                at: 1_793_000_001_111.0,
                window: "plane-2".into(),
                visible: false,
            },
            SlowMoment::AnswerSpan {
                command: "sandbox_state".into(),
                class: "git".into(),
                queued_ms: 40,
                work_ms: 832,
                at: 1_793_000_001_222.0,
            },
            SlowMoment::AnswerSummary {
                at: 1_793_003_600_000.0,
                since: 1_793_000_000_000.0,
                commands: vec![AnswerSpread {
                    command: "sandbox_state".into(),
                    class: "git".into(),
                    n: 133,
                    p50_ms: 872,
                    p99_ms: 2_400,
                }],
            },
            SlowMoment::WorkStart {
                ms: 42_000,
                at: 1_793_000_001_333.0,
            },
            SlowMoment::Typing {
                ms: 310,
                at: 1_793_000_001_444.0,
                since: 1_793_000_000_444.0,
                window: "main".into(),
                keys: 12,
                streaming: 3,
                hops: vec![TypingHop {
                    name: "echo".into(),
                    n: 12,
                    p50_ms: 20,
                    p99_ms: 310,
                }],
                hot: 4,
                front: None,
                opening: false,
                render_ms: 90,
                terminal_ms: 2,
                react: vec![StallRendered {
                    name: "PlaneView".into(),
                    ms: 90,
                    self_ms: 20,
                    commits: 3,
                }],
                events: vec![StallCounted {
                    name: "terminal-output".into(),
                    n: 4,
                }],
                listeners: vec![StallCounted {
                    name: "terminal-output".into(),
                    n: 5,
                }],
                answers: vec![StallCounted {
                    name: "sendInput".into(),
                    n: 6,
                }],
                marks: vec![StallCounted {
                    name: "tab-switch".into(),
                    n: 7,
                }],
            },
        ];
        for one in sent {
            assert_eq!(SlowMoment::from(Slow::from(one.clone())), one);
        }
    }

    #[test]
    fn a_work_start_is_written_with_the_release_this_build_is_of() {
        let slow = Slow::from(SlowMoment::WorkStart {
            ms: 42_000,
            at: 1_793_000_000_000.0,
        });
        assert_eq!(
            slow,
            Slow::WorkStart {
                ms: 42_000,
                at: 1_793_000_000_000,
                release: env!("CARGO_PKG_VERSION").into(),
            }
        );
    }

    #[test]
    fn a_time_before_1970_or_not_a_number_is_kept_as_1970() {
        for at in [-5.0, f64::NAN, f64::INFINITY] {
            let slow = Slow::from(SlowMoment::Answer {
                command: "x".into(),
                ms: 1_000,
                at,
                hot: 0,
            });
            assert!(matches!(slow, Slow::Answer { at: 0, .. }), "{at}");
        }
    }
}
