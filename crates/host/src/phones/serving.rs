// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **One phone's admitted link, served the client protocol and nothing else** (#9758, ADR 0136
//! §2): what it reads of the host, and each action it sends.
//!
//! **The link's first bytes are the client protocol's magic**, and a link that opens with any
//! other ends. There is no way from here to the session protocol.
//!
//! **The link ends as its phone is removed**, once the outcome of each action the phone had begun
//! is written, so a phone that removed itself hears that it did. That is waited for beside
//! everything else, and for [`LAST_WORDS`] at most, so a link whose phone reads nothing, or whose
//! host is writing to it, ends all the same. An action it had begun is judged again as it is
//! carried out, and finds no record.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use futures::{SinkExt as _, StreamExt as _};
use purlis_client_protocol::{
    APPROVAL_KEYS, Acted, Approves, CONVERSATION, Change, Cursor, FOLLOWS, Followed, FromClient,
    FromHome, MAGIC, MOST_CLIENT_FRAME_BYTES, Moved, READS, Reading, Reads, SCREEN, ScreenShown,
    Snapshot, VERSION,
};
use purlis_session_protocol::hostlink::Heard;
use purlis_session_protocol::version::{self, Refused, Speaks, Version};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::task::JoinSet;
use tokio_util::codec::{Framed, LengthDelimitedCodec};

use super::view::View;
use super::{Linked, Phones};
use crate::hosting::{Hosting, Watching};
use crate::recording::PhoneEvent;

/// How long after an ask is sent to a phone an Allow of it does nothing: the window's own settle
/// time (`docs/ui-primitives.md`).
pub(crate) const SETTLES_FOR: Duration = Duration::from_millis(1500);

/// How often the host looks whether a chat moved while a phone follows. An ask wakes the link by
/// itself.
const LOOKED_EVERY: Duration = Duration::from_secs(1);

/// How often a quiet link is told the host's time.
const TOLD_EVERY: Duration = Duration::from_secs(30);

/// **How a phone's link is paced** (#9757), by the host alone and never by the phone's word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Pace {
    /// How often the host says again that the person is at a phone that follows and was heard
    /// lately.
    pub(crate) attends_every: Duration,
    /// How long after its phone was last heard, by any frame of its link, a phone that follows
    /// has the person: the home's link pings it every 10 seconds, and it answers each ping
    /// while its app runs, and nothing while it is suspended or its network is gone.
    pub(crate) heard_within: Duration,
    /// How long one write to the phone may take before its link ends: a phone that takes in
    /// nothing holds no link for ever.
    pub(crate) write_within: Duration,
}

impl Default for Pace {
    /// Said again every 10 seconds, heard within 25, so through one lost answer to the link's
    /// ping every 10 (`hostlink::Liveness`), and a write within 20.
    fn default() -> Pace {
        Pace {
            attends_every: Duration::from_secs(10),
            heard_within: Duration::from_secs(25),
            write_within: Duration::from_secs(20),
        }
    }
}

/// The most actions of one link at work at once: past it no more is read of the link.
const MOST_AT_WORK: usize = 8;

/// Why a phone that looked at too many screens reads no more of them yet.
const LOOKED_ENOUGH: &str = "this phone has looked at too many screens in a minute: wait a moment, \
                             and try again";

/// Why a phone that began to follow too many conversations follows no more of them yet.
const FOLLOWED_ENOUGH: &str = "this phone has opened too many chats in a minute: wait a moment, and \
                               try again";

/// The most bytes one frame to a phone is: above the most the host holds of every project's asks,
/// and its chats.
const MOST_HOME_FRAME_BYTES: usize = 4 * 1024 * 1024;

/// The longest a link whose phone was removed is kept open to write what the phone had begun.
const LAST_WORDS: Duration = Duration::from_secs(1);

/// **Serves `linked` over `io`** until either side ends it or its phone is removed.
pub(crate) async fn serve<S>(
    hosting: Hosting,
    linked: Linked,
    io: S,
    heard: Heard,
    pace: Pace,
) -> Result<(), Refused>
where
    S: AsyncRead + AsyncWrite + Send + Unpin,
{
    let (device, link) = (linked.device.clone(), linked.number);
    hosting.phone_linked(&device);
    seen(&hosting, &device, true).await;
    let served = tokio::select! {
        biased;
        () = async {
            linked.ended().await;
            tokio::time::sleep(LAST_WORDS).await;
        } => Ok(()),
        served = follow_and_act(&hosting, &linked, io, &heard, pace) => served,
    };
    drop(linked);
    hosting.phone_unlinked(&device, link);
    seen(&hosting, &device, false).await;
    served
}

/// Keeps when `device` was linked, and tells who reads the phones that it came or went.
async fn seen(hosting: &Hosting, device: &str, came: bool) {
    let (hosting, device) = (hosting.clone(), device.to_owned());
    let _ = tokio::task::spawn_blocking(move || {
        if let Some(phones) = hosting.phones() {
            phones.keep_last_seen(&device, hosting.phones_clock());
        }
        if came {
            hosting.recorded(&PhoneEvent::Linked { device: &device });
        }
        hosting.phones_changed();
    })
    .await;
}

/// **The one screen a link watches** (#9918): the id the phone gave it, how many it was sent, and
/// the watch, which ends as this is dropped.
struct Watched {
    id: u64,
    sent: u64,
    watching: Watching<ScreenShown>,
}

/// **The one conversation a link follows** (#10351): the id the phone gave it, and the follow, which
/// ends as this is dropped.
struct FollowedChat {
    id: u64,
    watching: Watching<Followed>,
}

/// What the link that follows `followed` is sent next, and never where it follows nothing.
async fn next_batch(followed: Option<&FollowedChat>) -> Followed {
    match followed {
        Some(followed) => followed.watching.next().await,
        None => std::future::pending().await,
    }
}

/// `shown`, as the frame a phone that follows as `id` is sent now.
fn a_batch(hosting: &Hosting, id: u64, shown: Followed) -> FromHome {
    FromHome::Conversation {
        id,
        at_ms: hosting.phones_clock_ms(),
        shown: Box::new(shown),
    }
}

/// The next screen of what `watched` watches, and never where nothing is watched.
async fn next_screen(watched: Option<&Watched>) -> ScreenShown {
    match watched {
        Some(watched) => watched.watching.next().await,
        None => std::future::pending().await,
    }
}

/// Which of a chat a phone began to be shown.
#[derive(Clone, Copy)]
enum Began {
    Watching,
    Following,
}

/// Notes that `device` began to be shown the chat `chat` in its run `run`, off the runtime.
async fn is_recorded(began: Began, hosting: &Hosting, device: &str, chat: String, run: String) {
    let (hosting, device) = (hosting.clone(), device.to_owned());
    let _ = tokio::task::spawn_blocking(move || {
        let (device, chat, run) = (&device, &chat, &run);
        hosting.recorded(&match began {
            Began::Watching => PhoneEvent::Watched { device, chat, run },
            Began::Following => PhoneEvent::Followed { device, chat, run },
        });
    })
    .await;
}

/// What a link that follows was last sent.
struct Following {
    revision: u64,
    told_at: Instant,
    /// What it was told it approves with, which is of this phone alone and so of no revision.
    approves: Option<Approves>,
}

async fn follow_and_act<S>(
    hosting: &Hosting,
    linked: &Linked,
    io: S,
    heard: &Heard,
    pace: Pace,
) -> Result<(), Refused>
where
    S: AsyncRead + AsyncWrite + Send + Unpin,
{
    let (device, link) = (linked.device.as_str(), linked.number);
    let Some(phones) = hosting.phones().cloned() else {
        return Ok(());
    };
    let speaks = Speaks::new([Version {
        major: VERSION.0,
        minor: VERSION.1,
    }]);
    let (agreed, io) = version::answer_to(io, &speaks, MAGIC).await?;
    // What this phone's build knows: a change of a later minor is never sent it.
    let minor = agreed.minor;
    // The codec's one limit is both ways': a client's own, far lower, is checked as it is read.
    let mut codec = LengthDelimitedCodec::new();
    codec.set_max_frame_length(MOST_HOME_FRAME_BYTES);
    let mut io = Framed::new(io, codec);
    let mut following: Option<Following> = None;
    let mut shown: HashMap<String, Instant> = HashMap::new();
    let mut at_work: JoinSet<FromHome> = JoinSet::new();
    let mut watched: Option<Watched> = None;
    let mut followed: Option<FollowedChat> = None;
    // Each action of the phone's that is on disk, by the id it was sent as.
    let (kept, mut on_disk) = tokio::sync::mpsc::unbounded_channel::<u64>();
    let mut woken = hosting.asks_woken();
    let mut look = tokio::time::interval(LOOKED_EVERY);
    look.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut attend = tokio::time::interval(pace.attends_every);
    attend.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    // When the phone last sent a frame of the client protocol; its link hears its answers to
    // the home's pings too.
    let mut said_at = tokio::time::Instant::now();
    let within = pace.write_within;
    loop {
        tokio::select! {
            // Ended first: a removed phone is sent only the outcomes of what it had begun.
            biased;
            () = linked.ended() => {
                // What the phone had begun is answered before the link ends: its own removal too.
                while let Some(done) = at_work.join_next().await {
                    if let Some(said) = done.ok().and_then(|said| said.known_at(minor)) {
                        write(&mut io, &said, within).await?;
                    }
                }
                return Ok(());
            }
            frame = io.next(), if at_work.len() < MOST_AT_WORK => {
                let Some(frame) = frame else { return Ok(()) };
                let frame = frame?;
                said_at = tokio::time::Instant::now();
                if frame.len() > MOST_CLIENT_FRAME_BYTES {
                    return Err(Refused::TooLong { most: MOST_CLIENT_FRAME_BYTES });
                }
                match serde_json::from_slice(&frame) {
                    Ok(FromClient::Follow(follow)) => {
                        following = None;
                        // The phone follows only while its app is in front (#9757), or for the
                        // 25 seconds it keeps its link after (#10363).
                        hosting.phone_attends(device, link);
                        let sent = first(hosting, &phones, device, follow.since.as_ref(), minor);
                        following.replace(send(&mut io, &mut shown, sent, minor, within).await?);
                    }
                    Ok(FromClient::Act { id, act }) => {
                        let (hosting, device) = (hosting.clone(), device.to_owned());
                        let just_shown: Vec<String> = shown
                            .iter()
                            .filter(|(_, at)| at.elapsed() < SETTLES_FOR)
                            .map(|(digest, _)| digest.clone())
                            .collect();
                        let kept = kept.clone();
                        at_work.spawn(async move {
                            let (keeps, is_kept) = tokio::sync::oneshot::channel();
                            let too_soon =
                                |digest: &str| just_shown.iter().any(|one| one == digest);
                            let act = hosting.act_of_a_phone(&device, act, too_soon, keeps);
                            // Said before this task ends, so before what the action came to.
                            let says = async {
                                if is_kept.await.is_ok() {
                                    let _ = kept.send(id);
                                }
                            };
                            let ((), outcome) = tokio::join!(says, act);
                            FromHome::Acted { id, acted: Box::new(Acted::from(outcome)) }
                        });
                    }
                    Ok(FromClient::Read { id, read }) => {
                        let (hosting, device) = (hosting.clone(), device.to_owned());
                        let looked_enough = minor >= SCREEN.1
                            && read.what == Reads::History
                            && !phones.may_look(&device);
                        at_work.spawn(async move {
                            let read = if minor < READS.1 {
                                Reading::Refused {
                                    why: "a read needs client protocol 1.2".to_owned(),
                                }
                            } else if minor < CONVERSATION.1 && read.what == Reads::Conversation {
                                Reading::Refused {
                                    why: "a conversation needs client protocol 1.5".to_owned(),
                                }
                            } else if minor < SCREEN.1 && read.what == Reads::History {
                                Reading::Refused {
                                    why: "a screen's history needs client protocol 1.6".to_owned(),
                                }
                            } else if looked_enough {
                                Reading::Refused { why: LOOKED_ENOUGH.to_owned() }
                            } else {
                                hosting.read_for_a_phone(&device, read).await
                            };
                            FromHome::ReadAnswer { id, read: Box::new(read) }
                        });
                    }
                    // A phone before 1.6 knows no such frame, and is sent no screen.
                    Ok(FromClient::Watch { .. } | FromClient::Unwatch { .. })
                        if minor < SCREEN.1 => {}
                    Ok(FromClient::Watch { id, chat, run }) => {
                        // The first ends before the second begins: a phone watches one.
                        drop(watched.take());
                        if !phones.may_look(device) {
                            let frame = FromHome::Screen {
                                id,
                                n: 1,
                                at: hosting.phones_clock(),
                                screen: Box::new(ScreenShown::OpenOnYourComputer { from_before: false, waits: false }),
                            };
                            write(&mut io, &frame, within).await?;
                            continue;
                        }
                        let watching = hosting.watch_for_a_phone(device, &chat, &run);
                        if watching.is_shown() {
                            is_recorded(Began::Watching, hosting, device, chat, run).await;
                        }
                        watched = Some(Watched { id, sent: 0, watching });
                    }
                    Ok(FromClient::Unwatch { id }) => {
                        watched = watched.take().filter(|one| one.id != id);
                    }
                    // A phone before 1.8 knows no such frame, and is sent no batch.
                    Ok(FromClient::FollowChat { .. } | FromClient::UnfollowChat { .. })
                        if minor < FOLLOWS.1 => {}
                    Ok(FromClient::FollowChat { id, chat, run, since }) => {
                        // The first ends before the second begins: a link follows one.
                        drop(followed.take());
                        if !phones.may_follow(device) {
                            let enough = Followed::Refused { why: FOLLOWED_ENOUGH.to_owned() };
                            write(&mut io, &a_batch(hosting, id, enough), within).await?;
                            continue;
                        }
                        let watching = hosting.follow_for_a_phone(device, &chat, &run, since);
                        if watching.is_shown() {
                            is_recorded(Began::Following, hosting, device, chat, run).await;
                        }
                        followed = Some(FollowedChat { id, watching });
                    }
                    Ok(FromClient::UnfollowChat { id }) => {
                        followed = followed.take().filter(|one| one.id != id);
                    }
                    Err(why) => return Err(Refused::Malformed(why.to_string())),
                }
            }
            Some(id) = on_disk.recv() => {
                if let Some(taken) = (FromHome::Taken { id }).known_at(minor) {
                    write(&mut io, &taken, within).await?;
                }
            }
            Some(done) = at_work.join_next() => {
                if let Some(acted) = done.ok().and_then(|acted| acted.known_at(minor)) {
                    write(&mut io, &acted, within).await?;
                }
            }
            _ = woken.changed(), if following.is_some() => {
                moved(hosting, linked, &mut io, &mut following, &mut shown, minor, within)
                    .await?;
            }
            _ = look.tick(), if following.is_some() => {
                hosting.what_ran_out_ends().await;
                moved(hosting, linked, &mut io, &mut following, &mut shown, minor, within)
                    .await?;
            }
            // A phone that follows has the person only while it was heard lately: one whose app
            // is suspended, or whose network went, keeps its link up until the link's deadline
            // and says nothing (#9757).
            _ = attend.tick(), if following.is_some() => {
                if heard.last().max(said_at).elapsed() < pace.heard_within {
                    hosting.phone_attends(device, link);
                } else {
                    hosting.phone_unheard(device, link);
                }
            }
            // Behind an ask and whatever else moved, which is looked for again after each batch.
            shown = next_batch(followed.as_ref()), if followed.is_some() => {
                let over = matches!(shown, Followed::Refused { .. } | Followed::Gone {});
                if let Some(one) = &followed {
                    write(&mut io, &a_batch(hosting, one.id, shown), within).await?;
                }
                if over {
                    followed = None;
                }
            }
            screen = next_screen(watched.as_ref()), if watched.is_some() => {
                let over = matches!(screen, ScreenShown::Gone {});
                if let Some(one) = watched.as_mut() {
                    one.sent += 1;
                    let frame = FromHome::Screen {
                        id: one.id,
                        n: one.sent,
                        at: hosting.phones_clock(),
                        screen: Box::new(screen),
                    };
                    write(&mut io, &frame, within).await?;
                }
                if over {
                    watched = None;
                }
            }
        }
    }
}

/// What is sent at once, and the revision it brings the phone to.
struct Sent {
    frames: Vec<FromHome>,
    revision: u64,
    approves: Option<Approves>,
}

/// The change that says a phone approves with `approves`, at the view's own revision.
fn approves_changed(view: &View, approves: &Approves, now: u64) -> Change {
    Change {
        moved: Moved::Approves(approves.clone()),
        ..view.nothing(now)
    }
}

/// What a follow from `since` is sent first: the changes after it and the host's time, or a new
/// snapshot where the host cannot continue from it.
fn first(
    hosting: &Hosting,
    phones: &Phones,
    device: &str,
    since: Option<&Cursor>,
    minor: u16,
) -> Sent {
    let now = hosting.phones_clock();
    let approves = phones.approves(device, now);
    // Read before the view is taken: a read that failed before reads the computer again.
    let home_name = hosting.route().and_then(|route| route.home_name());
    hosting.phones_view(phones, |view| {
        let changes = since
            .and_then(|cursor| view.continues(phones.home(), cursor))
            .and_then(|revision| view.since(revision, now, minor));
        let frames = match changes {
            Some(changes) => changes
                .into_iter()
                .chain(
                    approves
                        .iter()
                        .map(|approves| approves_changed(view, approves, now)),
                )
                .chain([view.nothing(now)])
                .map(|change| FromHome::Change(Box::new(change)))
                .collect(),
            None => {
                let store = hosting.outcomes_store();
                let shown = view.snapshot(phones.home(), home_name.as_deref(), &store, now);
                vec![FromHome::Snapshot(Box::new(Snapshot {
                    approves: approves.clone(),
                    ..shown
                }))]
            }
        };
        Sent {
            frames,
            revision: view.revision(),
            approves: approves.clone(),
        }
    })
}

/// Sends a phone that follows what moved since it was last sent anything, or the host's time
/// where nothing has for a while.
async fn moved<S>(
    hosting: &Hosting,
    linked: &Linked,
    io: &mut Framed<S, LengthDelimitedCodec>,
    following: &mut Option<Following>,
    shown: &mut HashMap<String, Instant>,
    minor: u16,
    within: Duration,
) -> Result<(), Refused>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let (Some(last), Some(phones)) = (following.as_ref(), hosting.phones()) else {
        return Ok(());
    };
    let (device, now) = (linked.device.as_str(), hosting.phones_clock());
    let approves = phones.approves(device, now);
    let news = approves
        .as_ref()
        .filter(|_| approves != last.approves && minor >= APPROVAL_KEYS.1);
    let quiet = last.told_at.elapsed() >= TOLD_EVERY;
    let (after, sent) = (
        last.revision,
        hosting.phones_view(phones, |view| {
            let news = news.map(|approves| approves_changed(view, approves, now));
            if view.revision() == last.revision {
                let one = news.or_else(|| quiet.then(|| view.nothing(now)))?;
                return Some(Sent {
                    frames: vec![FromHome::Change(Box::new(one))],
                    revision: view.revision(),
                    approves: approves.clone(),
                });
            }
            view.since(last.revision, now, minor).map(|changes| Sent {
                frames: changes
                    .into_iter()
                    .chain(news)
                    .map(|change| FromHome::Change(Box::new(change)))
                    .collect(),
                revision: view.revision(),
                approves: approves.clone(),
            })
        }),
    );
    let sent = match sent {
        Some(sent) => sent,
        // Nothing moved, and it is not quiet for long.
        None if hosting.phones_view(phones, |view| view.revision() == after) => return Ok(()),
        // More moved than the host keeps.
        None => first(hosting, phones, device, None, minor),
    };
    // Nothing this phone's version knows moved: it is at the revision, and told nothing.
    if sent.frames.is_empty() {
        if let Some(last) = following.as_mut() {
            last.revision = sent.revision;
        }
        return Ok(());
    }
    *following = Some(send(io, shown, sent, minor, within).await?);
    Ok(())
}

/// Sends `sent`, each frame as a phone of `minor` knows it and none it does not, each `within`
/// its time, and notes when each ask in it was: what an Allow of it is judged by.
async fn send<S>(
    io: &mut Framed<S, LengthDelimitedCodec>,
    shown: &mut HashMap<String, Instant>,
    sent: Sent,
    minor: u16,
    within: Duration,
) -> Result<Following, Refused>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    for frame in sent
        .frames
        .into_iter()
        .filter_map(|frame| frame.known_at(minor))
    {
        write(io, &frame, within).await?;
        let at = Instant::now();
        match &frame {
            FromHome::Snapshot(snapshot) => {
                *shown = snapshot
                    .asks
                    .iter()
                    .map(|ask| (ask.digest.clone(), at))
                    .collect();
            }
            FromHome::Change(change) => {
                if let Moved::Ask(ask) = &change.moved {
                    shown.retain(|_, sent| sent.elapsed() < SETTLES_FOR);
                    shown.insert(ask.digest.clone(), at);
                }
            }
            FromHome::Acted { .. }
            | FromHome::ReadAnswer { .. }
            | FromHome::Screen { .. }
            | FromHome::Conversation { .. }
            | FromHome::Taken { .. } => {}
        }
    }
    Ok(Following {
        revision: sent.revision,
        told_at: Instant::now(),
        approves: sent.approves,
    })
}

/// Writes `frame` to the phone, or ends its link where the phone takes none of it in `within`: a
/// phone that reads nothing holds no task here, nor the person's place at it, for ever.
async fn write<S>(
    io: &mut Framed<S, LengthDelimitedCodec>,
    frame: &FromHome,
    within: Duration,
) -> Result<(), Refused>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let said = serde_json::to_vec(frame).map_err(|why| Refused::Malformed(why.to_string()))?;
    match tokio::time::timeout(within, io.send(bytes::Bytes::from(said))).await {
        Ok(sent) => sent?,
        Err(_) => {
            return Err(Refused::Io(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                format!("the phone took in nothing for {within:?}, so its link ended"),
            )));
        }
    }
    Ok(())
}
