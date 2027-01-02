// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The session protocol: what a control lane's frames mean (FD-26, ADR 0068 §4).
//!
//! **It is small, public and versioned.** A handful of commands (list, start a hosted
//! program, attach and detach a view of a kind, write, resize, answer, stop, subscribe and
//! unsubscribe) and the events the host pushes. It is the half of the control lane that carries the compatibility promise (E5): a
//! client and a host one version apart (N−1) always talk. `charter attach`, the fleet MCP and
//! a runner's link are its clients, and LV-2a publishes it on its own.
//!
//! **The other half is the UI RPC** ([`crate::ui`]): what the app's window needs beyond this,
//! private to one build of the app and excluded from the compatibility promise. Both ride the
//! same control lane, each frame tagged with which it is, so a link carries both side by side.
//!
//! **Its version is the link's.** [`speaks`] is what a client offers and a host answers with
//! ([`crate::version`]), so the version negotiated before admission is this protocol's. A
//! minor only adds: a command, a field, an event kind. So a reader ignores fields it does not
//! know, and a host answers a command it does not know with [`UNKNOWN_COMMAND`] and carries on,
//! which is how a newer client learns an older host lacks it. A new major is a break, and a
//! host keeps speaking the major before its own.
//!
//! **On the wire,** each control frame is one JSON object with one key saying what it is:
//!
//! - `{"call":{"id":7,"command":"stop","chat":"<ULID>"}}`, a command, from the client;
//! - `{"reply":{"re":7,"ok":"done"}}` or `{"reply":{"re":7,"refused":{"code":"…","why":"…"}}}`,
//!   its answer, from the host, in any order relative to other answers ([`serve`] answers a
//!   link's calls side by side, and keeps the order of the commands about one chat);
//! - `{"pushed":{"event":{…}}}` or `{"pushed":{"missed":{…}}}`, from the host to a client that
//!   subscribed: ADR 0066's envelope, or word that events were missed, never a silent gap;
//! - `{"ui":{…}}`, a frame of the UI RPC ([`crate::ui`]).
//!
//! Every word on the wire is snake_case: keys, command words, answer kinds, refusal codes and
//! the words a value carries, such as a chat's state (`needs_you`). The one exception is a
//! pushed event's `kind`, which keeps ADR 0066's dotted names (`run.started`). A project is named by its
//! stable id (`[project] id` in its `charter.toml`), never by a path. The whole format is
//! recorded in ADR 0068, *Amended by FD-26* (V76).
//!
//! Terminal bytes never cross as JSON: an attach opens a view ([`crate::view`]) on a stream of
//! its own, and only the bytes typed into a chat ride the lane, in base64.
//!
//! **The host holds hosted programs, each with views of a kind** (ADR 0068, amended for
//! #1994). A chat's harness and a shell are hosted programs, and so is a browser from spec 2;
//! a terminal view is one kind of view, and a browser view another. So the commands say "start
//! a hosted program" ([`Command::StartProgram`]) and "attach a view of kind X"
//! ([`Command::AttachView`]), never "start a chat". The 1.0 words a client one version behind
//! still sends, `start`, `attach` and `detach`, are carried out as those, and answered in their
//! own words: a [`Host`] never hears them.
//!
//! `tests/fixtures/session-protocol.jsonl` records a frame of every kind this version says.
//! A test reads each back as it was recorded, so a change that would stop an older peer
//! reading one fails CI: that file is the compatibility promise, written down. Each variant's
//! word comes from an exhaustive `match` ([`Command::word`] and its kin), so a new variant does
//! not compile without one, and fails that test until its frame is recorded.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

use bytes::Bytes;
use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinSet;

use crate::asks::{
    AnswerOnce, AnswerToCarry, AskAnswered, AskChange, AskCursor, AskOutcome, AskShown,
    AsksNowHeld, AsksSnapshot,
};
use crate::auth::Scope;
use crate::code::{BundleSha256, SendId};
use crate::grants::Power;
use crate::link::{Acceptor, Link, LinkError, Opener};
use crate::phones::{PairingText, PhonesNow};
use crate::ui;
use crate::version::{Build, Speaks, Version};
use crate::view::{Limits, Views};

/// The session protocol's current version.
///
/// 1.1 added hosted programs and views of a kind (#1994): `start_program`, `attach_view`,
/// `detach_view`, the `program_started` answer and an `attached` view's `kind`.
///
/// 1.2 added what a chat needs to run in the host (#1998): holding and letting go of a project
/// (`hold_project`, `let_go_of_project`), the full start (a program's id, run and number, its
/// persona, profile, size, conversation to resume, first message and the person's opt-out of
/// the sandbox, and the window's own [`Launch`]), `close` beside `stop`, `readiness`, a started
/// program's number and process, a listed chat's number and run, and two pushed notices: a
/// program `ended`, and a view `view_ended` for good.
///
/// 1.3 added what moves a chat's hooks into the host (#2000): the host deals each chat's
/// number (`deal`, answered `dealt`, and `dealt_already` for numbers that went out before), and
/// each line a held project's hooks write is pushed to the window that holds it (`heard`) and
/// answered from there (`reply_heard`).
///
/// 1.4 added a chat's confinement in the host (#1999): `confine` starts a chat's proxy, and
/// what runs beside it, from the window's plan, answered `confined` with where it is; a start's
/// launch names the confinement it runs in; `change_reach` carries the window's answers to its
/// live asks and a port withdrawn, answered `reach_changed`; `reach_of` reads its board,
/// answered `reach`; `let_go_of_confinement` ends one; and the pushed notice `sandbox` tells
/// the window what each proxy refused, carried and asks about.
///
/// 1.5 added the kill switch held by the host (#2001, ADR 0071): `stop_all`, `rearm` (the
/// window's alone) and `kill_switch`, each answered with the switch's state (`kill_switch`), and
/// the `stopped` refusal of a start while every agent is stopped.
///
/// 1.6 added browsers (#2012): the program kind `browser`, the view kind `browser` whose stream
/// carries whole frames ([`crate::view::frames`]), a view's `role` and `rate` on `attach_view`,
/// and a listed program's `kind`.
///
/// 1.7 added a project's saving in the host (#2002): `start_saving`, `stop_saving` and
/// `fetch_project`, the window's alone, and the pushed notice `saving`, what one look of the
/// project's auto-save did; and the host's question to the window of who is mid-turn in a
/// workspace (`who_is_mid_turn`), which the window answers (`mid_turn`).
///
/// 1.8 added the event log written in the host (#2003): `record` carries one write the window
/// decided to the host, which writes it in the log it alone holds while chats run in it, in the
/// order the window sent them.
///
/// 1.9 added to what `record` carries (#2252): a held run's `begin` may hold the start's trust
/// event, written just before its `run.started`, and `taken_back` says a held start was put
/// aside. A window sends a host before 1.9 the trust event on its own, and no `taken_back`.
///
/// 1.10 added the kept board (#2194, CONTEXT.md): `board_moved` tells the host each move the
/// window made on its copy of a held project's chats and Needs you, and `board`, answered
/// `board`, reads the host's kept board whole.
///
/// 1.11 added browsers for chats (#2013): `browse` carries one act to a browser
/// ([`crate::browsing::Act`]), answered `browsed`, or refused `browser_refused` in the driver's
/// words or `browser_ended`; a browser's start may say what it reaches (`reach`,
/// [`crate::browsing::BrowserReach`]).
///
/// 1.13 added what a window that comes back to a host that outlived it needs (#2006):
/// `programs_of`, answered `programs`, says each program a held project still has, running or
/// ended, with what the window takes it back by; `quit` says the window is quitting, so the host
/// ends every program as a quit and stops, where a link that ends without it is a crash the host
/// waits out (ADR 0068 §2); and `board` is refused `too_large` where the kept board is more than
/// one answer carries.
///
/// 1.14 added taking a browser over (#2014): `take_over` and `hand_back`, answered `driving`
/// with who drives now; `browser_input`, one event of the person's aimed at what a frame showed
/// ([`crate::browsing::Input`]), refused `not_driving` unless the person drives and
/// `input_missed` where the page has moved on; `size_browser`; a listed browser's `driver`; and
/// a browser view's frames name what they show ([`crate::view::frames::AIMED_JPEG`]).
///
/// 1.15 added a browser's reach Asks (#2018): `browse` may carry what the browser reaches from
/// that act on (`reach`), and `browsed` says the sites new to the project it asked about
/// (`asked`).
///
/// 1.16 added the window hearing a chat its host composes by its names (#2407): a start with no
/// launch may name the id of the confinement the host composes for it (`confinement`), which
/// the host then names to the link the start came on, whose proxy asks that link, and whose
/// place `program_started` answers (`confined`).
///
/// 1.17 added a relaying host telling its client when its link to the other host is down and
/// when it is back (#2496, ADR 0078 as amended 2026-10-17): the pushed notices `link_down`, with
/// why, and `link_back`.
///
/// 1.18 added logins purlis performs in a chat's browser (#2016): `log_in` carries a declared
/// login, the address and the values from the vault ([`crate::browsing::LogIn`]), to a browser,
/// answered `browsed` once the browser is handed back, or refused `browser_refused` in words
/// that carry no value. The window's alone ([`crate::grants::Power::LogIn`]): no relayed link
/// sends it.
///
/// 1.21 added what changed on a browser's page (#2137): the act `changes` answers the lines of
/// the page's tree new or gone since it was last read; and a snapshot's or a find's lines mark
/// each element laid out wholly outside what the page's viewport shows (`(out of view)`). A
/// host before 1.21 refuses `changes`.
///
/// 1.22 added a window taking back its runner chats' sandboxes after a re-link (#2511, ruled
/// 2026-10-17): `take_back`, sent by a relaying host on each link it makes for one window,
/// names that window, and is answered `taken_back` with the confinements of the chats that
/// window started over the links before, which the host names to this link.
///
/// 1.23 added what a host leaves out of a plan made on another machine (#2510): `confined` may
/// name the services of the host's machine the plan gave the chat for it alone, which the host
/// started it without (`left_out`), and the name of that machine (`host_name`).
///
/// 1.24 is unused: the change it was kept for needed no new word on the wire.
///
/// 1.25 added a desktop removing a runner (#2525, ADR 0078 §3): `unpair`, sent by the desktop
/// on its link to the runner, takes it out of the runner's peers. A host before 1.25 refuses
/// it `unknown_command`, and the runner's container and home, where its peers are, are
/// removed all the same.
///
/// 1.26 added what the window allowed a chat alone, for a chat its host composes by its names
/// (#2590): a start that names its `confinement` may name those services of the host's machine
/// (`alone`), which the host leaves out of the confinement it composes where its own sandbox
/// does not give them, names in `left_out`, and asks about.
///
/// 1.27 added kept browser logins (#2021, the person's rulings of 2026-10-18): a browser's
/// start may name the kept login it opens from (`kept`), and `log_in` the kept login the browser
/// keeps once it ends (`keep`) ([`crate::browsing::KeptLogin`]). Both name a profile and a login,
/// never a value, and are the window's alone ([`crate::grants::Power::LogIn`]): no relayed link
/// sends either.
///
/// 1.28 added how a hosted program's run is sandboxed (#2636): each program `programs` answers
/// says how its host applied the sandbox to its run (`sandbox`), read by the host from what it
/// started, never from the start.
///
/// 1.29 added that record to a program's start (#2692): `program_started` says how its host
/// applied the sandbox to the run it started (`sandbox`), so a window hears it of a chat its
/// host composed by its names as it starts.
///
/// 1.30 added a relaying host telling its client a project it no longer holds for it (#2645,
/// ADR 0078 as amended 2026-10-20): the pushed notice `not_held`, with the project and the
/// other host's words, said when a link to the other host could not hold a project the client
/// holds as what its link stands on was carried over to it.
///
/// 1.31 added a window naming itself to its own host (#2623): `name_window`, the first command
/// on a link, carries the name the window keeps for that link across its restarts, so a
/// relaying host names the window by it to the other host and the window takes back its runner
/// chats after a restart. The window's alone, never sent on, and never shown by `Debug`. A host
/// before 1.31 refuses it `unknown_command`, and its window takes nothing back after a restart.
///
/// 1.32 added the host holding every client to its device's browser budget (#2611): a browser's
/// start past it is refused `device_full`. A host before 1.32 starts it; the window's own count
/// kept its starts within the budget there.
///
/// 1.33 added the window reaching a pool's runner through its own host (#2679, ADR 0078 §4):
/// `relay_to`, the first command on a window's link after its `name_window`, has the desktop's
/// host relay that link to the runner it keeps under the name, and `link_down` says when the
/// runner answered with another key than the one pinned for it (`key_changed`).
///
/// 1.34 added code over the link (#2046, ADR 0078 §7): `take_code` has the host take a git
/// bundle the client writes on a code stream into a repository of a project it holds, and
/// `give_code` has it write one of that repository's branches back, each answered `code` with the
/// refs the transfer left ([`crate::code`]); and a `hold_project` that names no `project_path`,
/// which a host that keeps its own projects holds where it keeps them. Both code commands are the
/// window's alone, relayed for it. A host before 1.34 refuses each `unknown_command`, and a hold
/// with no path `malformed`.
///
/// 1.35 added the page a browser view shows (#2300): an origin frame on the view's stream
/// (`view::frames::ORIGIN`), the origin of the page the browser shows and nothing else of its
/// address, sent where it changes and before the image in the view's snapshot. A view of a link
/// before 1.35 is sent images alone.
///
/// 1.36 added a refusal code of its own for a browser whose engine cannot make its sandbox on
/// the host's machine (#2899): `no_engine_sandbox`, its `why` the binary's words for it. A host
/// before 1.36 refuses it `not_started` in the same words, which its window reads by them.
///
/// 1.37 added a browser engine's first download, told as it goes (#2207): the pushed
/// `engine_download` says how far the download for a browser's start has come (`done`, of `total`
/// where that is known), a few times a second at most, and `cancel_engine_download` stops it,
/// keeping nothing of it. The window's alone ([`crate::grants::Power::Browser`]): a host pushes
/// it only to a link of 1.37 or later that may start a browser.
///
/// 1.38 added a runner's browsers (#2050, spec #2041): `remote-link` may start a browser, attach
/// a view of one, send a chat's acts to it, drive it for the person and have purlis log it in,
/// each as the desktop's host relaying its window ([`crate::grants`]), never from a kept login
/// or keeping one, which stay on the device they were made on. A runner before 1.38 refuses each
/// `not_allowed`, and its window's chats there have no browser.
///
/// 1.39 added a window taking its browsers back after a crash (#2025): `programs_of` answers a
/// held project's browsers too, each with who drives it (`driver`) and the note the window keeps
/// of it in the host (`note`), which a browser's start may carry and `note_program` replaces. A
/// note is the window's own, which the host keeps for it and never reads, at most
/// [`ProgramNote::MOST`] bytes. And each browser says the identity of every login the host
/// performed in it, or that it opened from (`logins`): the host's own record, which no note can
/// unsay; a login named with no identity is recorded as an empty one. A login names its
/// identity (`identity`). The window's alone ([`crate::grants::Power::Reattach`]). A host of an
/// earlier minor answers no browser, and a window that comes back to it ends them as nothing
/// takes them back.
///
/// 1.40 added a host saying it records a hook line under the project as it holds it (#3400):
/// each `heard` it pushes says so (`pathless`), and the window's reply to that line names no
/// project path, which such a host never used. A host before 1.40 says nothing of it, and is
/// sent the path as before.
///
/// 1.41 added a host's own event log over a link (#3393, ADR 0078 §7): `log_end` answers the
/// host's device and the last `seq` of its log, and a `subscribe` whose `since` names that device
/// is pushed each line of the log after it, then each as it is written, as `event`, and a gap as
/// `missed`. A link that may read it, the window's or its host's relaying it, is pushed it; one
/// whose `since` names no such device is pushed none of it, as before. A host before 1.41 refuses
/// `log_end` `unknown_command`, and its window reads none of its log. And the kill switch says
/// which runners a desktop's stop stopped (`runners`), and that a stop found a host stopped
/// already (`already`), so a runner stopped from its own command line is not re-armed by its
/// desktop (#2051).
///
/// 1.42 added a program that ends with its window (#3274): a start from this machine's window
/// may say so (`ends_with_its_window`), and the host then ends that program as soon as its last
/// window link ends without a `quit`, rather than keeping it for the window to come back to. A
/// grade's chat is started so (SK-16): only the window that started it watches it. The word is
/// the window's alone ([`crate::auth::Scope::LocalUi`]): a host takes it from no other link, so
/// a relayed start keeps its program as any other. A host before 1.42 ignores the word and keeps
/// the program as any other, and the window ends it as it comes back, as nothing takes it back.
///
/// 1.43 added a desktop's profiles on its runner (#2049, spec #2041): `keep_profile`, sent by
/// the desktop on its own link to the runner, has the runner keep a profile of that name in a
/// folder of its own ([`ProfileToKeep`]: its name, harness, sandbox-only mark and pinned
/// version, and nothing of the desktop's folder), and answers `profile_kept` with whether its
/// harness says it is signed in there. A host before 1.43 refuses it `unknown_command`, and its
/// pool's chats run on the profiles the runner has of its own.
///
/// 1.44 added a chat moving between the desktop and a runner (#2048, spec #2041): `take_code`
/// with `moving` takes a repository's work tree over onto the branch and work the client sends,
/// where it is still what the two ends last agreed, and `give_code` with `with_work` sends the
/// work tree's uncommitted work back as its branch's snapshot; `take_conversation` and
/// `give_conversation` carry the chat's conversation into and out of the harness folder of the
/// profile it runs on there, on a code stream, answered `conversation` with where the
/// harness's declaration keeps it. The window's alone, relayed for it. A host before 1.44 reads
/// no `moving` or `with_work` and refuses the conversation commands `unknown_command`, so the
/// window moves no chat to or from one.
///
/// 1.45 added Inspect (#2028): `inspect` opens the real DevTools of the page a browser the person
/// drives shows, its front end `width` by `height`, answered `done`, or refused `not_driving`;
/// sent again while open, it only sizes them. A view of the kind `inspector` is DevTools' frames,
/// as a browser view's are, and `inspector_input` is one event of the person's into them,
/// refused `not_driving` or `input_missed` as `browser_input` is. The hand-back closes them. The
/// window's alone, on its own host ([`crate::grants::Power::Inspect`]): never relayed, and never
/// any other scope's. A host before 1.45 refuses `inspect` `unknown_command`.
///
/// 1.46 added files across a browser's edge (#2020): `browse` may carry the acts `downloads`,
/// `upload` (files of the chat's folder the window names, which the host copies into the
/// browser's own folder, following no link) and `save_download` (a download brought into the
/// chat's folder as a new file); and `browsed` says the downloads that began or moved on since
/// the act before (`downloads`), each by a plain name, its origin and its size, never a path. A
/// host before 1.46 cannot read any of the three acts. The window sends the two that name a
/// chat's folder only to its own host, which is its own build, and refuses them for a chat on a
/// runner.
///
/// 1.48 added the runner a relayed link reached (#3417, ADR 0078 amended 2026-10-21): a host
/// answers `relay_to` from a window of 1.48 or later with `relayed_to`, the runner it resolved
/// the name to as `<pool>/<runner>`, a draining one too. A host before 1.48, or one answering a
/// window before it, answers `done` and names none.
///
/// 1.49 added a pool's own browser frame limits (#3297, spec #2041 story 53): a browser's start
/// may say how its views over a link between hosts are held (`link_frames`: frames a second and
/// the widest frame, each within its bounds), which the window gives as it starts a runner
/// chat's browser on its pool's runner, from the pool's settings. A host before 1.49 ignores the
/// field and holds every such view to spec #2041's defaults, so the window holds that runner's
/// views to the defaults too. 47 was passed over.
///
/// 1.50 added a profile's settings on its runner (#3448, spec #2041): `keep_profile` may carry
/// the profile's settings files (`settings`: each by its path under the harness's settings
/// folder and its bytes, the files a made profile imports and never a credential file), which
/// the runner then keeps in that profile's folder in place of the ones it kept before. Left out,
/// the runner leaves the settings it keeps as they are. A host before 1.50 ignores the field, so
/// the desktop sends it only to a runner of 1.50 or later.
///
/// 1.51 added the clones a host holds in a workspace (#3811, spec #2041): `clones_of` answers
/// `clones`, the folder name of each repository a project it keeps has in the workspace's
/// folder, so a chat moving off a runner brings back a clone the runner chat made there. The
/// window's alone ([`crate::grants::Power::Code`]), relayed for it. A host before 1.51 refuses
/// it `unknown_command`, so the window asks only one of 1.51 or later, and a clone a runner
/// before it made stays there.
///
/// 1.52 added a desktop's profile taken off its runner (#4047, spec #4023): `forget_profile`,
/// sent by the desktop on its own link to the runner as it takes a profile off the pool, has the
/// runner forget a profile it keeps for that desktop, with its folder and so its sign-in there,
/// answered `done`. A profile the runner keeps of its own, or for another desktop, stays as it
/// is: from 1.57 that is answered `done` too, since nothing of this desktop's has the name
/// (#4060), where a host from 1.52 to 1.56 refuses it. A host before 1.52 refuses it
/// `unknown_command`, and the profile stays kept there.
///
/// 1.53 added a profile whose harness its runner is still fetching (#4008, spec #4023):
/// `profile_kept` may answer [`ProfileStanding::Fetching`] while the runner fetches the harness
/// version the profile pins, which a look started, so the window says so and asks again once the
/// fetch has ended. A desktop before 1.53 reads it as `cannot_tell`, as it reads any word a later
/// minor adds.
///
/// 1.54 added where each such clone came from (#3985, spec #2041): `clones` may carry `origins`,
/// the `origin` URL of each clone's own configuration there, by its folder name, as the
/// runner's git keeps it and only where it is a forge's HTTPS or SSH address with no sign-in in
/// it. A runner sends it only to a link of 1.54 or later; one before 1.54 sends none, and a
/// window before it ignores the field. The window holds every URL to its own rules again and
/// gives a clone it makes fresh that remote.
///
/// 1.55 added the person's Allow of a persona's tools to a chat's start on a runner (#4071, spec
/// #2041): `start_program` may carry `tools_allowed`, the digest of what the person allowed on the
/// desktop, which a runner holds to its own reading of the persona, and which never reaches the
/// persona's hosts. Named only by the window or its host's relay. A host before 1.55 ignores the
/// field, so its chats arm no tool, as before.
///
/// 1.56 added a profile's settings in batches (#4081, spec #2041): `stage_profile_settings`
/// carries part of them ([`SettingsBatch`], each within a control frame, a large file in several
/// pieces), held on that link alone, and a `keep_profile` naming how many files were staged
/// (`settings_staged`) keeps them all at once, or none. The paired desktop's alone, on its own
/// link, as `keep_profile` is ([`crate::grants::Power::KeepProfile`]). A host before 1.56 refuses
/// it `unknown_command`, so the desktop sends such a runner what one `keep_profile` carries, as
/// it did.
///
/// 1.57 added the profiles a runner keeps for its desktop (#4060, spec #4023): `kept_profiles`,
/// sent by the desktop on its own link to the runner, answers `profiles`, the name of each
/// profile the runner keeps for that desktop and for no other, never one of its own. The desktop
/// asks it before it forgets the ones no longer chosen for the pool, or no longer on the
/// desktop. Carried out and refused as `keep_profile` is. A host before 1.57 refuses it
/// `unknown_command`, and the desktop forgets nothing it was not asked to there.
///
/// 1.58 added a runner removed outside purlis (#4149): `link_down` may say `gone`, the runner a
/// relaying host links to no longer there (a Docker runner whose container Docker no longer
/// lists), which the host does not link to again on its own, so the window offers to make it
/// again. A window before 1.58 ignores the field and reads it as any link that is down.
///
/// 1.59 added a sign-in's redirect (#4044, spec #4023): `sign_in_redirect` has a runner's host hand
/// the browser's answer to a login waiting on the runner's loopback, and answers only whether the
/// login took it. Its target is that login's own path alone, so nothing else on the runner's
/// loopback is reached. The paired desktop's, on its own link. A host before 1.59 refuses it
/// `unknown_command`, and the sign-in says so.
///
/// 1.60 added each chat's prompt key (#3369): a random secret its hooks key the digests of its
/// prompts by ([`PromptKey`]). A window's `launch` may carry it (`prompt_key`); a start the host
/// composes itself is given one by the host. The host keeps it with the program in memory alone,
/// and answers it in `program_started` and `programs` (`prompt_key`), so the window that started
/// or takes back the chat digests what it types under the same key. A host before 1.60 ignores
/// the field and answers none, and its chats' prompts are marked under no key.
///
/// 1.61 added sending only what changed of a profile's settings (#4088, spec #2041):
/// `settings_held` answers the path and digest of each settings file a runner holds for the
/// desktop on this link, read off its disk at that moment, and `keep_profile` may carry
/// `settings_changed`, which has the runner keep what it holds with what was staged in place and
/// what it names removed, only where the whole result is the digest it names. Carried out and
/// refused as `keep_profile` is. The desktop sends such a runner all of them on any refusal, and a
/// host before 1.61 is sent all of them, as before.
///
/// 1.62 added the Skill studio's flag to a chat's start on a runner (SK-20b, #3084): `start_program`
/// may carry `plane_skills`, whether the plane's skills reach the chat as the desktop read the
/// flag, which a runner arms the chat by in place of its own machine's flag, unless the project requires
/// its skills, which reach the chat whatever this says (#4344). Taken only from the window or its
/// host's relay. A host before 1.62 ignores the field and reads its own flag, as
/// before.
///
/// 1.63 added a grade asked for from a terminal (SK-61, #3241): `ask_grade`, `terminal`'s alone,
/// is pushed as `grade_asked` to the one `local-ui` link that holds the project, since the window
/// is where a grade runs. It answers with `answer_grade`, tells each step with `grade_step`, which
/// the asking link is pushed, and is pushed `stop_grade` once that link has gone. An older host
/// refuses `ask_grade` `unknown_command`, and an older window is never asked.
///
/// 1.64 lets a runner stage more of a profile's settings (spec #4275, #4279):
/// `stage_profile_settings` holds them to [`MOST_PROFILE_SETTINGS_STAGED_BYTES`] and
/// [`MOST_PROFILE_SETTINGS_STAGED_FILES`], so a pool's limit above what a runner before held can
/// be used. No frame changes. A runner before 1.64 is held to what it staged before, and the
/// desktop says so before it sends.
///
/// 1.65 lets a pool's limits reach what a runner holds a send of code to (spec #4275, #4282):
/// `take_code` may carry `held`, the most bytes and longest time the desktop gives this send,
/// which the host takes up to [`crate::code::HIGHEST_BUNDLE_BYTES`] and
/// [`crate::code::LONGEST_TRANSFER_SECS`]. Only ever a send to the host: what a host writes back
/// stays held to [`crate::code::MOST_BUNDLE_BYTES`]. A host before 1.65 ignores the field and
/// holds a send to what it always did, so the desktop holds it there too and says so.
///
/// 1.66 lets a runner keep a Claude Code profile's user-scope MCP servers (#3846): a keep may stage
/// `mcp-servers.json` among its settings, which the runner puts into that profile's state file. No
/// frame changes. A runner before 1.66 refuses a settings file it does not know, so it is sent none.
///
/// 1.67 has a runner answer `programs_of` on a link between hosts, with what was opened for the
/// window that link named (#4271, ruled 2026-11-01). No frame changes. A relay does not ask a
/// runner before 1.67, which would refuse it, and answers that no program is known of.
///
/// 1.68 tells a window that a runner's programs are not known (#4684): a relay refuses
/// `programs_of` [`PROGRAMS_NOT_KNOWN`] for a runner before 1.67, which it does not ask, so the
/// window keeps what it knows of the chats there rather than settling them as gone. A window
/// before 1.68 is answered no programs, as before.
///
/// 1.69 has a host answer `repos_held` (#4569): every repository in the projects it keeps, with
/// each one's refs and each file of its work tree that no commit has, for a desktop to prove a
/// chat's fresh runner holds nothing it lacks before it lets that runner go. The window's alone.
/// A window does not ask a host before 1.69, and lets go of no fresh runner of one.
///
/// 1.70 has a browser find where a page sends it to sign in (`find_login_form`, #4995): a page of
/// purlis's own followed to its login form, nothing typed, before the person is asked about a
/// login there; and a login says the origin of its form where it isn't the page's (`form`). A
/// host before 1.70 refuses the first, so nothing is recorded, and fills a login on its page's
/// origin alone, so a login whose form is elsewhere fills nothing there.
///
/// 1.71 pages a terminal view's history (#4742, spec #4724): `attach_view` may carry `history`,
/// the most lines of history its snapshot draws above the screen, the newest, and `attached`
/// then carries `older`, how many lines the host keeps above them. A pane opens on its screen
/// and a page, and attaches again with more as the person scrolls up. A host before 1.71
/// ignores the field and draws the whole history, as before, and answers no `older`: there is
/// nothing more to ask for.
///
/// 1.72 has purlis put one vault value into one field of a browser a chat is using (#5115, spec
/// #5100): `describe_field`, an act no chat's tool sends, reads the field the person is asked
/// about (its frame's origin, label and kind), and `fill_secret`, the window's alone, fills it,
/// the engine checking the field's own frame against the approved origin at that moment. A host
/// before 1.72 refuses both, so nothing is filled.
///
/// 1.73 reads whether a browser's page asks to sign in (`asks_to_sign_in`, #5121, spec #5100): an
/// act no chat's tool sends, which a window sends before it reads a login's values, so a browser
/// that holds the login answers "already logged in" with no vault opened. A host before 1.73
/// refuses it, and the login goes as it always did. And a login a chat chose starts clean on its
/// own site, which a host before 1.73 doesn't do, so no such login is sent to one.
///
/// 1.74 lets a page holding a filled secret leave for another site (#5230, the person's rulings
/// SF-14 and SF-15): `fill_secret` may carry `also`, the other origins the key is approved for,
/// where a form on the page may be sent, and a browser's reach may carry `answered`, the sites the
/// person allowed when its chat asked. A host before 1.74 ignores both, and holds the browser to
/// the fill's site as before.
///
/// 1.75 starts every login that fills clean on its own site (#5272), a declared one too, and
/// clears all the site stores, so no login is sent to a host before. A form that doesn't appear
/// on the load after is refused [`NO_LOGIN_FORM_ON_CLEAN_LOAD`]. No fill is sent to a host before
/// either, nor a field read for one ([`KNOWS_FILLS_KEPT_OUT`]).
///
/// 1.76 says a login refused before it ran (#5251): [`LOGIN_NOT_RUN`], so a window keeps the
/// person's Allow once, and what it knows of the browser's session, for a login that never began.
/// A host before 1.76 refuses such a login [`BROWSER_REFUSED`], and the window spends both as it
/// always did. And a kept login may name its form's origin (#5167), which a browser opened from it
/// reaches from its start; a host before 1.76 ignores it.
///
/// 1.77 has a host say the skills it armed a chat it composed with (SK-15h, #4218):
/// `program_started` and `programs` may carry `armed_skills`, each skill's name and level alone
/// ([`ArmedSkill`]), at most [`MOST_ARMED_SKILLS`], so a window shows a runner's chat the set its
/// runner handed it. It gives the chat nothing: the window only lists and types them. A host
/// before 1.77 says none, and the window says the runner does not say them.
///
/// 1.78 has a runner's host record its chats' turns and carry them back with its code (#5427,
/// ADR 0068 as amended 2026-11-08): `give_code` may carry `with_turns`, and the host then names
/// and bundles every `refs/purlis/turns/…` the repository holds beside its branches; and
/// [`Command::UndoTurn`] has the host put back the files of a turn of one of its chats under its
/// own idle check. A host before 1.78 records no turn of a chat on it: it is asked for none and
/// sent no undo, and the window says why such a chat has no turn.
///
/// 1.79 has the desktop sign its profile in on its runner over its own link to it
/// ([`Command::StartSignIn`]): the runner runs its own `purlis profile sign-in` with pipes, held to
/// the link it was asked on, read with [`Command::SignInNext`], typed to with
/// [`Command::SignInInput`] and ended with [`Command::EndSignIn`] or the link's end. A link proves
/// the runner by its key, so a sign-in asked over it reaches that runner and no other, where one
/// run through the cluster's own `kubectl exec` reaches the pod of a name. A host before 1.79 is
/// signed in on as before.
///
/// 1.80 has a host note what a chat's harness started outside its process group
/// ([`Command::NoteStrays`], #5806): asked as the harness's hook says it started a background
/// shell or a monitor, so those end with the harness however it ends, on its own or on a
/// signal from outside, where before only an end the host made reached them. An older host
/// refuses it `unknown_command`, so it is not asked, and such a chat's strays end only with an
/// end the host makes, as before.
///
/// 1.81 has a host that composes a chat say the skills its persona names that the chat started
/// without there (SK-5d, #2977): `program_started` may carry `skills_not_there`
/// ([`SkillsNotThere`]), the harness skills its harness does not have on the host's machine and
/// the built-in skills the host's purlis has none of, by name alone, each list at most
/// [`MOST_ARMED_SKILLS`]. The window says them on the chat's tab, naming its runner, as it says a
/// chat's on this machine. A host before 1.81 says none, and its chat is shown none.
///
/// 1.82 has a host audit a skill change made at the person's terminal on an org's project
/// (SK-11a, #6030, ADR 0100 as amended 2026-11-10): [`Command::AuditSkillChange`], `terminal`'s
/// alone, carries one install, update or removal ([`SkillChangeAudit`]), and the host writes it
/// in the event log it holds, saying the terminal made it, answering only once it is durable. The
/// terminal is given no write of its own: the host composes the entry, of three kinds alone. A
/// host before 1.82 refuses it `unknown_command`, and the terminal changes nothing.
///
/// 1.83 has a host that composes a chat say the rest of what it started without there (#6078),
/// as a chat on this machine is told it: another workspace's skill its persona names that is not
/// there, a plane skill that could not be loaded or that the repo leaves out, with why, and a
/// repo skill named like a built-in one ([`SkillsNotThere`]). And `programs` carries it too, so a
/// window that takes the chat back says it again. A host before 1.83 says only 1.81's, and only
/// to its start.
///
/// 1.84 holds a confinement's live asks open while the person is Quiet (#6007, ADR 0121 decision
/// 13): [`ReachChange::HoldAsksOpen`] on [`Command::ChangeReach`] says whether a connection held
/// past its minute waits on, at most `purlis_core::sandbox::asks::MOST_HELD_OPEN` in all. A host
/// before 1.84 is not sent it, and its connections time out at their minute as before.
///
/// 1.85 has a host hold a chat's program still, and let it go on ([`Command::Hold`], #6015, ADR
/// 0076 §4): its whole process group stopped as Ctrl-Z stops it, when the chat reaches its budget
/// or is found looping and the person is asked, and continued on their answer. The window's
/// alone. An older host refuses it `unknown_command`, so it is not asked, and such a chat is
/// asked about with its program left running.
///
/// 1.86 has a login's sign-in start where the chat named it (#6291, ADR 0067 as amended
/// 2026-11-12): [`crate::browsing::LogIn::start`], an address on the login's page's site or its
/// form's, opened as written in place of the login's page, the host judging it again before it
/// opens. A host before 1.86 would drop it and open the login's page, so no login with one is
/// sent to it, by a window or by a host that relays to a runner.
///
/// 1.87 has a host give up a confinement's held connection the chat moved on from (R-290, Q240):
/// [`ReachChange::GiveUp`] on [`Command::ChangeReach`] names the host and port, and what is held
/// there ends now as a timeout does, told as one, so the window writes its block on the one
/// timeout path. A host before 1.87 is not sent it, and such a connection is a block only once
/// its hold runs out.
///
/// 1.88 has a host take a block's Allow next time · once (T1-34, R-291):
/// [`ReachChange::AllowNext`] on [`Command::ChangeReach`] lets the chat's next attempt at a host
/// on with no ask, and that attempt uses it up; [`ReachChange::ForgetNext`] removes one not used
/// yet; and [`ReachNow::next`] lists those waiting, which the window's Allowed list shows. Its
/// proxy tells [`SandboxTold::UsedNext`] as an attempt uses one up and
/// [`SandboxTold::DroppedNext`] as one ends without its attempt, so the window audits each end
/// (Q278). A host before 1.88 is not sent them, and the window says it can't allow a next
/// attempt there.
///
/// 1.89 has a host keep with a chat's program what of every pool's programs and files its
/// sandbox held as it started ([`Launch::pools_held`]), and `programs` answers it
/// ([`HeldProgram::pools_held`]), so a window that takes the chat back asks it to restart by the
/// sandbox it started with, not by one compiled now. A host before 1.89 keeps none, and the
/// window cannot say which pools such a chat holds.
///
/// 1.90 tells a browser's views what its page is and lets the person step through its history
/// (#6938): a page frame on the view's stream (`view::frames::PAGE`), its whole address, title
/// and load state, sent where any changes and before the image in the view's snapshot; and
/// `browser_input` may carry the person's Back, Forward, Reload or Stop
/// ([`crate::browsing::Input::Navigate`]), refused as any input is unless the person drives. A
/// view of a link before 1.90 is sent no page frame, and a host before 1.90 is sent no step.
///
/// 1.91 tells a browser's views its other pages, and lets the person watch another (#6989): a
/// page frame lists the browser's pages as `browser_pages` lists them to its chat
/// ([`crate::browsing::PageShown::pages`]: each one's id, scrubbed title and origin, and which is
/// current), and `browser_input` may carry the person's pick of one
/// ([`crate::browsing::Input::Watch`]), refused as any input is unless the person drives. It
/// lists the browser's downloads too, as `browser_downloads` lists them to its chat
/// ([`crate::browsing::PageShown::downloads`]: each one's id, name, state and how far it came,
/// #6990). A view of a link before 1.91 is sent neither list, and a host before 1.91 is sent no
/// pick.
///
/// 1.92 has a relaying host link again now when the window asks (`link_now`, #7134), its Try
/// now while the link to a runner is down; and say `link_down` again while it is down each time
/// why changes, so the window says what the last try found. A host before 1.92 is sent no
/// `link_now`.
///
/// 1.93 has a host read a file for its window ([`Command::ReadFile`], #6387): a path a chat on
/// it printed, as data, never a shell line, resolved there from the chat's own folder with every
/// link followed on the host's side, and held to the chat's workspace unless the person
/// answered an ask for it. Only a plain file is read, at most [`MOST_FILE_READ`] bytes, in
/// pieces of [`MOST_FILE_PIECE`]; a binary file, a device and a folder are not. An older host
/// is not asked, and its chat's paths stay no link.
///
/// 1.94 has a window name the families its resolution of the project's policy does not enforce
/// for a chat's confinement ([`Confine::lifted`], the Q308 follow-up): its board answers a host
/// nothing lists Allow with nobody asked (`asks`), or its proxy carries one (`network`), and the
/// host tells each ([`SandboxTold::Lifted`]) so the window logs it under the chat. A host
/// before 1.94 reads no families, and enforces both, as before; a runner applies its own locks over
/// them.
///
/// 1.95 tells a window that a runner's host answers and refuses (#7187): `link_down` may say
/// `refused` where the machine a pool reaches it through answers but its sign-in, Docker or
/// forwarding fails, which the relaying host does not retry on its own, and `host_key_changed`
/// where the machine presents another host key, CA or engine than the pinned one, a security stop
/// that is never retried on its own. A window before 1.95 ignores both fields and reads the link
/// as any link that is down, so its Reconnecting notice and Try now go on as they did; nothing is
/// sent to a host of any version for either.
///
/// 1.96 has a host end a chat's program as a hibernation ([`Command::Hibernate`], #7630, SC-4a,
/// ADR 0076 as amended 2026-11-25): the program is stopped, its engine dropped and its hosted
/// entry forgotten, and its end is kept as the host's own lowest act ([`Command::Hibernate`]), so a
/// close, a quit, a stop or the kill switch racing it wins. The window's alone. An older host
/// refuses it `unknown_command`, so the window does not offer Hibernate on a chat it runs.
///
/// 1.97 has a host say which file it keeps from its window ([`FileRead::Kept`], #7064): its
/// own purlis folders, a harness's sign-in and what no chat on it reads are never read, whatever
/// the reach, and says [`FileRead::Unsure`] where it could not tell; a file with several names is kept where one of its other names is in such a
/// folder (#7077). It reads only what is asked (#7078): a look reads a file's first 8 KiB to
/// tell text, and a piece its own bytes alone. A window before 1.97 is answered
/// [`FileRead::NotThere`] for a kept file, and a window asks a host to read a file
/// only from this version ([`KNOWS_KEPT_FILES`]).
///
/// 1.98 has a window name the Start a start is for ([`StartProgram::start`], #7864): a ULID-shaped
/// id the window made as the person pressed Start, which the host writes on its
/// `harness_spawn` line in its own diagnostic log, so the window's lines and the runner's join
/// up. A host before 1.98 ignores the field, and its line names no start; nothing else changes on
/// either side.
///
/// 1.99 has a chat's start on a runner name the settings its profile was last kept with
/// ([`StartProgram::profile_held`], #7863, ADR 0078 as amended 2026-11-27): the runner reads what
/// it holds of that profile for the desktop its link proved off its disk then, and starts the chat
/// only where that comes to the digest named; else it refuses [`PROFILE_CHANGED`] and starts
/// nothing, so the desktop keeps the profile again and starts it after. Named only by the window
/// or its host's relay. A host before 1.99 ignores the field, so a desktop names it, and skips the
/// keep before a start, only to a runner of 1.99 or later ([`KNOWS_PROFILE_HELD`]).
///
/// 1.100 has a host name the branches and snapshots it holds of one repository of a project it
/// keeps (`heads_held`, #7866, ADR 0078 as amended 2026-11-29), answered as a send's take is: a
/// window asks it once after the project is held again, and leaves out of its next send of that
/// repository every commit the runner named, rather than sending it whole. A wrong claim fails
/// safe, as a bundle's prerequisites are checked by hash: a send the runner refuses is made again
/// whole. A window does not ask a host before 1.100, and sends each repository whole once after
/// a hold again, as before.
///
/// 1.101 has a relaying host refuse a command it sent on and had no answer to as
/// [`NOT_ANSWERED`] (#3833), where it said [`NOT_STARTED`] before: the link to the other host
/// ended first, what came was no answer to it, or a start ran past its limit once handed to the
/// link, so it may have reached that host. Any relayed command may be refused so; one the relay
/// never handed to a link is still [`NOT_STARTED`]. A
/// window before 1.101 reads it as any code it does not know, a refusal whose `why` it shows; one
/// of 1.49 or later (#3702) also counts such a start as one that may have run, as it does every
/// code but those that say nothing started. A relay before 1.101 still says [`NOT_STARTED`], which
/// a window takes at its word, as before.
///
/// 1.102 has a relaying host keep the window's note of each program it relays (#3380), so a
/// window that comes back after a crash takes a runner's browsers back as it takes its own host's
/// (1.39, #2025). The relay answers a `local-ui` client's `note_program` itself, never sends it
/// on (a link between hosts still keeps no note), and puts each note into what the other host
/// answers a link of the same window to `programs_of`: notes come only from the relay the window
/// wrote them to, so a note in the other host's answer is replaced by the relay's, or none. A window sends a note of a browser on a
/// runner only to a host of 1.102 or later, so a relay before it, which sends one on to be
/// refused, is sent none; a window before 1.102 sends none, as before. Nothing changes on the
/// runner.
///
/// 1.103 has a client name its bundle's exact length in a send it holds ([`CodeHeld::bytes`],
/// #3070), and a host take nothing from a code stream that ends short of it: a send the window
/// gave up on resets its stream, which Yamux reads as its end. A host before 1.103 ignores the
/// field and relies on git's check of the pack, as before; a window before names none.
///
/// 1.104 has a host say who is open in a project it holds ([`Command::OpenChatsOf`], H1.1): each
/// chat program no client has closed, its chat's own id where its start named it, its number and
/// its folder, so the window's sweeper knows who is open without waiting for its own chats to come
/// back. A host before 1.104 refuses it `unknown_command`, and the window reads who is open as not
/// known, keeping every branch folder, as it did.
///
/// 1.105 has a host keep each chat's start policy, as its launch's `PURLIS_POLICY` spelled it,
/// and hand it back with the program ([`HeldProgram::start_policy`], #7729, R11): what a window
/// that takes the chat back after it restarted holds its forge route to. A host before 1.105
/// hands none, which the window reads as no recorded start.
///
/// 1.106 has a runner forward its chats' forge calls to the window on streams of their own
/// ([`crate::forge`], #8734, ADR 0128 D9 as amended 2026-12-03), which a relaying host joins to
/// the window's own link alone. A window before 1.106 drops a stream of a kind it does not know,
/// which ends it for the runner.
///
/// 1.107 has a window's start of a chat on a runner carry the chat's forge route on the desktop
/// ([`StartProgram::forge`], #8734): the runner makes doors of its own for the chat and carries
/// each of its forge connections to the window on a forge stream of its run. A host before 1.107
/// ignores it, and its chat keeps the token connections it had.
///
/// 1.108 has a window start a forge probe on a pool's runner ([`ProgramKind::Probe`], #8288,
/// ADR 0128 as amended 2026-12-05): the runner composes a fixed script in the sandbox of the
/// profile the start names, wired to the start's forge route, and pushes dry from the clone
/// [`StartProgram::probe_clone`] names. It is judged by its exit code alone ([`crate::probe`]),
/// and what the runner held for its route ends with it. A host before 1.108 cannot read the
/// kind, so a window sends a Probe only to a host of [`crate::probe::PROBES_FORGE`] or later.
///
/// 1.109 has a refusal carry its numbers and ids as data ([`Refusal::data`], #9345, D1 of
/// #9337), and splits [`NOT_STARTED`] where a program can tell its causes apart: a runner's host
/// refuses a send of code [`NO_ROOM`], [`CAME_SHORT`], [`OUT_OF_TIME`] or [`MISSING_BASE`], and a
/// relaying host refuses a command for a link that is down and being linked again
/// [`NOT_LINKED`], and for one that stopped [`LINK_STOPPED`], naming why in its data
/// ([`RefusalReason`]). A host says each only to a link of 1.109 or later
/// ([`KNOWS_TYPED_REFUSALS`], [`Refusal::said_to`]), and [`NOT_STARTED`] with no data to an
/// older one, as before: a window before 1.109 is never told a code it would read as "may have
/// started", and a relay before 1.109 still says [`NOT_STARTED`], which a window takes at its
/// word, as before. A field a host before 1.109 does not know it drops, as any. `heads_held`
/// also answers what the runner can do ([`Answer::Code`]'s `abilities`), so the window learns
/// it from the answer it already asks for.
///
/// 1.110 adds [`BUSY`] (#9352): a runner's host runs one take at a time of each repository of a
/// project, and a `take_code` or a `heads_held` that says it `waits` is refused `busy` at once
/// where it would have waited its turn, naming the running send where that send named itself
/// ([`CodeHeld::send_id`], [`RefusalData::send_id`]). Only a link of 1.110 or later is told it
/// ([`KNOWS_BUSY`]). Every other caller queues for its turn, as a host before 1.110, which reads
/// no `waits`, never says it.
///
/// 1.111 has a window's start of a chat on a pool's runner name the branch folder the chat
/// stands in ([`StartProgram::branch_folder`], #9608): the runner checks the branch out in the
/// same place in its clone, keeps the person's commit identity and the clone's `origin` there,
/// starts the chat in it and makes that chat's commits itself. A host before 1.111 drops the
/// field and would start the chat in the workspace's folder, so a window starts such a chat only
/// on one of [`KNOWS_BRANCH_FOLDERS`] or later.
///
/// 1.112 has a host say who holds the machine's build slots and who waits
/// ([`Command::BuildSlots`], #9561), for the window's Builds item. A host before 1.112 refuses
/// it `unknown_command`, which the window reads as no slots to show; a window before 1.112 never
/// asks.
///
/// 1.113 has a runner's host fetch proven commits from a forge into a quarantine no chat reaches
/// ([`Command::FetchForge`], #9362, D6 of #9337): each want by its exact commit, into one bare
/// repository per forge repository under its code store, and only then into the project's clone,
/// as `refs/purlis/forge/<role>`. It tells the link that asked how far it has come
/// ([`Pushed::CodeFetchProgress`]), numbers and a phase alone, never the forge's words; ends a
/// fetch at the bytes and the time it was given, and on [`Command::CodeDrop`]; refuses one past
/// its bytes [`OVER_SIZE`]; and says it can fetch ([`Ability::FetchForge`]) only to a link of
/// [`FETCHES_FORGE`] or later, so a window asks only a runner reached through a relay that knows
/// the commands. A host before 1.113 refuses them `unknown_command`.
///
/// 1.114 resumes a send of code that was cut off (#9353). A send names its bundle's SHA-256 and
/// its own id ([`CodeHeld::sha256`], [`CodeHeld::send_id`], now 128 bits), and a runner keeps
/// what an ended send brought. `code_resume` ([`Command::CodeResume`]) answers how much it holds
/// of one and that part's SHA-256, the next send goes from there ([`CodeHeld::from`]), and
/// `code_drop` ([`Command::CodeDrop`]) lets go of it. A send from any other place is refused
/// [`WRONG_OFFSET`]. `heads_held` says it can ([`Ability::Resumes`]). A window asks neither
/// command of a runner that does not say so, and a runner tells [`WRONG_OFFSET`] only to a link
/// of 1.114 or later ([`KNOWS_RESUME`]).
///
/// 1.115 has a host hold its projects' permission asks and take their answers (#9756, ADR 0135
/// as it applies to asks). The window gives its own host a project's asks as it shows them
/// ([`Command::HoldAsks`]), for a chat on this machine and for one on a runner alike. A client
/// follows them from a cursor ([`Command::FollowAsks`]): a snapshot at a revision
/// ([`Pushed::Asks`]), then each change ([`Pushed::AskChanged`]). An `answer` that carries
/// `once` ([`Command::Answer`]) lands once, on the ask as it was shown, and is answered
/// [`Answer::AskAnswered`]: the first answer wins, and a later one is told who answered. The
/// host has the window that gave it the ask carry the answer out ([`Pushed::CarryAnswer`],
/// [`Command::AnswerCarried`]). An `answer` without `once` is refused, as a host before 1.115
/// refuses every one; such a host refuses the new commands `unknown_command`, and a window
/// ([`HOLDS_ASKS`]) then answers its chats' asks itself, as before.
///
/// 1.116 has a host say which phones are paired with it, and take one out (M82, ADR 0136). The
/// window and a terminal list them ([`Command::Phones`]) and remove one
/// ([`Command::RemovePhone`]), which ends its links at once, and a link that subscribed is told
/// that something of them changed ([`Pushed::PhonesChanged`]) and asks again. A phone itself
/// speaks none of this: it is the `phone` scope, which no link of this protocol is admitted as.
/// A host before 1.116 refuses the commands `unknown_command`, which a window reads as a host
/// that pairs no phone ([`PAIRS_PHONES`]), and no client is sent the push but one of 1.116 or
/// later. The window alone turns the route phones come in on on and off ([`Command::SetRoute`],
/// #9759), and reads how it stands with the phones ([`PhonesNow::route`]). It has a pairing
/// code made ([`Command::PairPhone`], answered [`Answer::PairingCode`], #9760), confirms the phone
/// that used it by the number the phone shows ([`Command::ConfirmPhone`]) and cancels it
/// ([`Command::CancelPairing`]). None of it is relayed, since a runner has no phones.
///
/// 1.117 has a host hand the window a message the person sent a chat from a paired phone
/// (#9764): [`Pushed::DeliverMessage`], to a window's link of 1.117 or later that holds the
/// chat's project ([`DELIVERS_MESSAGES`]), answered with [`Command::MessageDelivered`]. A host
/// with no such window refuses the phone's message, and a host before 1.117 never pushes one.
///
/// 1.118 has a first send of code be the tips alone (#9929, ADR 0078 as amended 2026-12-19).
/// `take_code` may name `shallow`, the commits its bundle carries without their parents, cut by
/// git at depth 1 on the client; the host records each it does not hold in the repository's
/// `shallow` file before it takes the bundle, and puts the file back where git refuses the take.
/// A host before 1.118 ignores the field and git refuses such a bundle there, so a window sends
/// one the history whole ([`CUTS_SHALLOW`]). A host says it cuts only where its code records a
/// cut ([`Ability::CutsShallow`]).
///
/// 1.119 has the window give its host what a paired phone's screens show of a project
/// (#9913): names, finished work and the person's marks ([`Command::PhoneSummary`]). A phone's
/// read of a chat's report or changes is pushed to a window's link of 1.119 or later
/// that holds the chat's project ([`Pushed::ReadForAPhone`], [`READS_FOR_PHONES`]), which masks
/// it and answers with [`Command::PhoneRead`].
///
/// 1.120 has a host tell the window whether a paired phone has the person at its screen
/// (#9757): [`Pushed::AtAPhone`], to a link of 1.120 or later that reads the phones
/// ([`TELLS_AT_A_PHONE`]), at once where a phone has them as it subscribes and then as that
/// moves. The window counts the person away only where none of its windows has the keyboard and
/// no phone has them; from a host before 1.120 it hears nothing, and goes by its windows alone.
/// And it shares what was seen and snoozed: the window's summary names each ask snoozed and
/// seen ([`crate::phones::PhoneSummary::snoozed`], [`crate::phones::PhoneSummary::seen`]), and a
/// phone's mark of an ask is pushed to a window's link of 1.120 or later that holds its project
/// ([`Pushed::MarkForAPhone`]), which keeps it in the project's records and answers with
/// [`Command::PhoneMarked`]. A host with no such window refuses the phone's mark.
///
/// 1.121 has the window's summary say what a phone's Chats tab shows of each open chat
/// (#10098, [`crate::phones::PhoneSummary::about`]): its workspace, the chat that started it,
/// whether it is a task, its persona and harness, and, only where a phone may read the chat, its
/// last line and its branch, each masked. A host before 1.121 reads the summary without it, and
/// a window before it sends none, so its phones are told nothing of it.
///
/// 1.122 has a persona's Allow kept one tool line at a time (#10140, spec #10133):
/// `start_program` may carry `tools_allowed_lines`, the digest of each tool line the person
/// allowed on the desktop, and the runner arms each tool whose line, as it reads the persona,
/// has a digest named, and no other. A desktop sends `tools_allowed`, the whole list's digest,
/// only where every line and the hosts are allowed there, so a host before 1.122, which ignores
/// the new field and reads `tools_allowed` alone, arms no tool of a persona allowed in part. A
/// start that names the lines is held to them, whatever `tools_allowed` says; one from a desktop
/// before 1.122 names `tools_allowed` alone, held as before. Named only by the window or its
/// host's relay, as `tools_allowed` is.
///
/// 1.123 has a phone's read of a chat's conversation (#10104): the host pushes it, with the page
/// asked for, to a window's link of 1.123 or later that holds the chat's project
/// ([`crate::phones::PhoneReads::Conversation`], [`READS_CONVERSATIONS`]), which answers with the
/// page masked. A window before 1.123 is never pushed one, and the phone is told to open the
/// conversation on the computer.
///
/// 1.124 has a chat's terminal screen shown to a phone as masked text (#9918, ADR 0139): the host
/// pushes the watch to a window's link of 1.124 or later that holds the chat's project
/// ([`Pushed::WatchForAPhone`], [`SHOWS_SCREENS`]), which answers with a whole masked screen now
/// and each time it moves ([`Command::PhoneScreen`]), and the host says when the phone watches no
/// more ([`Pushed::UnwatchForAPhone`]). A page of the terminal's history is a read
/// ([`crate::phones::PhoneReads::History`]). A window before 1.124 is pushed neither, and the
/// phone is told to open the screen on the computer.
///
/// 1.125 has the branch folder a chat starts in say what its branch was cut from (#10313,
/// [`BranchFolder::base`]), which the runner records for that branch, so `purlis worktree update`
/// there fetches it. A runner before 1.125 ignores the field; from a desktop before 1.125 it
/// hears of no base, and a fetch there asks the remote for its default branch.
///
/// 1.126 has the window start a chat a paired phone asks for (#9914, ADR 0135 §4): the host pushes
/// the project and the first message to a window's link of 1.126 or later that holds the project
/// ([`Pushed::StartForAPhone`], [`STARTS_FOR_PHONES`]). The window picks the persona, the harness
/// and the folder, starts the chat by the gates its own starts pass, and answers with its number
/// ([`Command::PhoneStarted`]), on its next link where the first ended. A host with no such window refuses the phone's start.
///
/// 1.127 has a chat's conversation followed for a phone (#10351, ADR 0135): the host pushes the
/// follow, with the cursor the phone goes on from, to a window's link of 1.127 or later that holds
/// the chat's project ([`Pushed::FollowForAPhone`], [`FOLLOWS_CONVERSATIONS`]), which sends one
/// batch of masked entries at a time ([`Command::PhoneConversation`]), each answered once the
/// phone's link took it, and the host says when the phone follows no more
/// ([`Pushed::UnfollowForAPhone`]). A window that learns a value to mask says so
/// ([`Command::ForgetPhoneConversations`]), and every phone lets go of the conversations it keeps. A
/// message from a phone names its action ([`crate::phones::MessageToDeliver::action`]). A window
/// before 1.127 is pushed no follow, and its phone reads by page.
///
/// 1.128 has a window that meets a host of another build ask it to stand down (#10478, ADR 0068
/// §2): the host stops where it has no program and no project is held or saved in it, and refuses
/// with [`IN_USE`] otherwise, ending nothing ([`Command::StandDown`]). Each end says its
/// build as the version is agreed ([`crate::version::Build`]), beside this protocol's version and
/// not by it: an end of any version may say one, and one that says none is older than the field.
/// A host before 1.128 is never asked, and goes on until a quit.
///
/// 1.129 has a host say what each paired phone approves with (ADR 0136 as amended 2026-12-26):
/// [`crate::phones::PairedPhone::approves`], and the new key that waits for the person's press
/// ([`crate::phones::PairedPhone::waiting_key`]). The window alone settles it, by the key's hash
/// ([`Command::SettlePhoneKey`]). A host before 1.129 says neither and refuses the command
/// `unknown_command`; no phone gives such a host a new key.
///
/// 1.130 has the home answer its chats' quick questions itself (#10617, ADR 0134): the window tells
/// the host the facts of its chats that the host cannot read for itself, as each changes
/// ([`Command::TellHome`], [`DECIDES`]), and the host answers with what it holds that the window
/// should too ([`Answer::HomeHolds`]). It answers a chat's question from them, a window there or
/// not. A host before 1.130 is told nothing, and hands each question to the window as before.
///
/// 1.131 has a session host be the home of a project (#10618, ADR 0134): it opens it with no
/// window, and again each time the host starts ([`Command::OpenAtHome`], [`HOMES`]). A project
/// nobody approved on that machine stays closed and is asked about ([`HomeStands::Asks`]).
///
/// 1.132 has a window say whose bytes it types into a chat ([`Command::Write`], [`Whose`],
/// #10601), so the host can follow what the chat's prompt is known to hold. Bytes that do not say
/// are typed all the same, and leave that not known; a host before 1.132 ignores the word.
///
/// 1.133 has the window give its own machine's home what it masks (#10619, ADR 0134), in parts
/// ([`GivenMasks`], [`KNOWS_MASKS`]): digests and the keys they are made under, never a value. The
/// home says in its answer whether it takes any. A host before it is given none, so on it a window
/// alone allows a permission ask, as before.
///
/// 1.134 has the home settle what its chats say at their end while no window holds the project
/// (#2226, ADR 0134): the window tells which chats' reports and session records are the home's to
/// take, whose tab waits on a record and what the person stepped into (`settles_here`,
/// `records_here`, `smart_closing` and `stepped_in` of a chat in [`Command::TellHome`]). The home
/// says what it settled, which records it wrote and whether it writes one still (`settled`, `wrote`
/// and `writing` in [`Answer::HomeHolds`]), until the window says it knows each (`knows`). Each is
/// a field more in a frame of 1.130: a window before 1.134 says none, so nothing is settled or
/// written for it, and a host before it does neither.
///
/// 1.135 has a host say what a start it was sent came to (#10845), by the run it was to begin, past
/// its program's end and close ([`Command::StartCameTo`], [`SAYS_WHAT_STARTED`]): what a window
/// asks where the start's answer was lost. A host names itself anew each time it starts
/// ([`Command::WhichHost`]) and in each such answer, so the window knows whether the host that
/// answers is the one it asked before the start. A host before 1.135 refuses both
/// `unknown_command`.
///
/// 1.136 has the home carry a stop out, once it is pressed in a window (#2226, ADR 0134): the window
/// tells each press by an id (`presses` in [`Command::TellHome`]), and the home says what it makes
/// of each and which stops are under way (`stops` in [`Answer::HomeHolds`]). It has the window ask
/// as that moves ([`Pushed::HomeMoved`], [`HOME_STOPS`]). A host before 1.136 says no `stops`, and the
/// window carries each stop out itself, as before; a window before it presses none here.
///
/// 1.137 has a window say that a chat's screen, or a read of it, is on the computer because the chat
/// began before what the window knows of its secrets (#10585, ADR 0138 as amended 2026-12-28):
/// `from_before` in [`crate::phones::PhoneScreen::OpenOnYourComputer`] and
/// [`crate::phones::PhoneRead::OpenOnYourComputer`]. An end before 1.137 passes over it, and its phone
/// is told to open the chat on the computer, as before.
///
/// 1.138 has a host say whether a chat's prompt is empty, and type a line only where it is
/// (#10601, [`Command::PromptOf`], [`Command::TypeIfEmpty`], [`KNOWS_PROMPTS`]). The question and
/// the line are two commands of their own, so a host before 1.138 refuses both `unknown_command`
/// and types nothing.
///
/// 1.139 has the home give a window what it masks alone (#10619): what its chats read while no window
/// was there. The home's answer names the list, and the window takes it part by part
/// ([`Command::HomeMasks`], [`GIVES_MASKS`]). A window before it counts those chats as ones that may
/// repeat what it does not know, as it did.
///
/// 1.140 has a runner's host make room before it takes a send of code or starts a chat (#10752,
/// D-DISK-8): it says so to the link that asked while it does ([`Pushed::MakingRoom`],
/// [`MAKES_ROOM`]), and a refusal for want of room names what holds the disk, by kind and size
/// ([`RefusalData::holders`]). A start may be refused [`NO_ROOM`] too. A window before 1.140 reads
/// that refusal as before and is pushed no word of it.
///
/// 1.141 has a window tell a runner which commit of an ended chat's branch it has fetched, so the
/// runner may let that branch folder go (#10328, ADR 0078 as amended 2026-12-30,
/// [`Command::LetFolderGo`], [`LETS_FOLDERS_GO`]). The runner decides on its own disk, and says
/// why a folder stays. A host before 1.141 is never asked and keeps its folders; a window before
/// it asks for none, so nothing goes.
///
/// 1.142 has a runner's host say how full its disk is and what holds it, when its window asks
/// (#10756, D-DISK-13, [`Command::DiskHeld`], [`KNOWS_DISK_HELD`]), with the build outputs in its
/// branch folders beside them ([`HolderKind::BuildOutputs`]). A host before it refuses the ask
/// `unknown_command`, which the window reads as not known.
///
/// 1.143 has a window say of a chat's screen, a read of it or its conversation that it is kept from the
/// phone only until the window knows what the chat may show (#10619, ADR 0138 as amended 2026-12-31):
/// `waits` in [`crate::phones::PhoneScreen::OpenOnYourComputer`], in
/// [`crate::phones::PhoneRead::OpenOnYourComputer`] and in
/// [`crate::phones::PhoneConversation::OpenOnYourComputer`]. An older end passes over it, and its phone is
/// told to open the chat on the computer, as before.
///
/// 1.144 has a home say what it does not know of its chats' secrets, and by how many times that became so, and a
/// window that gave it its masks say that the person goes on from it (#10619, ADR 0138 as amended 2026-12-31):
/// `not_known` in [`Answer::HomeHolds`] and `goes_on` in the facts of [`Command::TellHome`]. A home before it
/// says nothing of it and passes over the word; a window before it reads past what the home says.
pub const VERSION: Version = Version {
    major: 1,
    minor: 144,
};

/// The version that first lets a branch folder go once its desktop has fetched its work
/// ([`Command::LetFolderGo`], #10328): a window asks nothing of a host before.
pub const LETS_FOLDERS_GO: Version = Version {
    major: 1,
    minor: 141,
};

/// The version that first says whether a chat's prompt is empty (#10601).
pub const KNOWS_PROMPTS: Version = Version {
    major: 1,
    minor: 138,
};

/// The version whose window is told that a project's home moved ([`Pushed::HomeMoved`], #2226).
pub const HOME_STOPS: Version = Version {
    major: 1,
    minor: 136,
};

/// The version that first gives a window what the home alone masks ([`Command::HomeMasks`], #10619).
pub const GIVES_MASKS: Version = Version {
    major: 1,
    minor: 139,
};

/// The version that first hears that a runner is making room ([`Pushed::MakingRoom`], #10752): a
/// link before is pushed no word of it.
pub const MAKES_ROOM: Version = Version {
    major: 1,
    minor: 140,
};

/// The version whose host first says how full its disk is and what holds it
/// ([`Command::DiskHeld`], #10756).
pub const KNOWS_DISK_HELD: Version = Version {
    major: 1,
    minor: 142,
};

/// The version that first takes what a window masks ([`Command::TellHome`], #10619): a host before
/// is given none.
pub const KNOWS_MASKS: Version = Version {
    major: 1,
    minor: 133,
};

/// **One part of what a window masks, for its project's home, or of what that home alone masks, for the
/// window** (#10619), as the core says it. Kept in memory alone: no `Debug` prints it, and it is wiped
/// as it is let go of.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct GivenMasks(String);

impl GivenMasks {
    pub fn new(part: String) -> Self {
        Self(part)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for GivenMasks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("GivenMasks(..)")
    }
}

impl Drop for GivenMasks {
    fn drop(&mut self) {
        zeroize::Zeroize::zeroize(&mut self.0);
    }
}

/// The version that first stands down for a window of another build (#10478): none is asked of a
/// host before.
pub const KNOWS_STAND_DOWN: Version = Version {
    major: 1,
    minor: 128,
};

/// The version that first says what a start came to (#10845).
pub const SAYS_WHAT_STARTED: Version = Version {
    major: 1,
    minor: 135,
};

/// The version whose host may be the home of a project (#10618).
pub const HOMES: Version = Version {
    major: 1,
    minor: 131,
};

/// The version whose host answers its chats' quick questions itself (#10617).
pub const DECIDES: Version = Version {
    major: 1,
    minor: 130,
};

/// The version whose window follows a chat's conversation for a phone (#10351).
pub const FOLLOWS_CONVERSATIONS: Version = Version {
    major: 1,
    minor: 127,
};

/// The version whose window starts a chat a phone asks for (#9914).
pub const STARTS_FOR_PHONES: Version = Version {
    major: 1,
    minor: 126,
};

/// The version whose window shows a phone a chat's terminal screen (#9918).
pub const SHOWS_SCREENS: Version = Version {
    major: 1,
    minor: 124,
};

/// The version whose window answers a phone's read of a chat's conversation (#10104).
pub const READS_CONVERSATIONS: Version = Version {
    major: 1,
    minor: 123,
};

/// The version whose host tells the window whether the person is at a phone (#9757).
pub const TELLS_AT_A_PHONE: Version = Version {
    major: 1,
    minor: 120,
};

/// The version whose window keeps a phone's mark and names the asks snoozed and seen (#9757).
pub const KEEPS_PHONE_MARKS: Version = Version {
    major: 1,
    minor: 120,
};

/// The version whose window answers a phone's read and gives what its screens show (#9913).
pub const READS_FOR_PHONES: Version = Version {
    major: 1,
    minor: 119,
};

/// The version whose window delivers a message from a phone (#9764).
pub const DELIVERS_MESSAGES: Version = Version {
    major: 1,
    minor: 117,
};

/// The version whose host records a send's cut commits, so a first send may be the tips alone
/// (#9929).
pub const CUTS_SHALLOW: Version = Version {
    major: 1,
    minor: 118,
};

/// **The most commits one `take_code` may name as cut** (1.118, #9929): each is a line the host
/// writes into a repository's `shallow` file.
pub const MOST_SHALLOW: usize = 64;

/// The version whose host first pairs phones (M82, ADR 0136).
pub const PAIRS_PHONES: Version = Version {
    major: 1,
    minor: 116,
};

/// The version that first holds its projects' asks and takes their answers (#9756).
pub const HOLDS_ASKS: Version = Version {
    major: 1,
    minor: 115,
};

/// The version that first fetches from a forge into a runner's quarantine (#9362): a link before
/// is told no [`Ability::FetchForge`].
pub const FETCHES_FORGE: Version = Version {
    major: 1,
    minor: 113,
};

/// The version that first resumes a send of code (#9353).
pub const KNOWS_RESUME: Version = Version {
    major: 1,
    minor: 114,
};

/// The version that first starts a chat in a branch folder of its runner's clone
/// ([`StartProgram::branch_folder`], #9608).
pub const KNOWS_BRANCH_FOLDERS: Version = Version {
    major: 1,
    minor: 111,
};

/// The version that first says [`BUSY`] (#9352): a link before is never told it.
pub const KNOWS_BUSY: Version = Version {
    major: 1,
    minor: 110,
};

/// The version that first says the typed refusals of 1.109 ([`NO_ROOM`], [`CAME_SHORT`],
/// [`OUT_OF_TIME`], [`MISSING_BASE`], [`NOT_LINKED`], [`LINK_STOPPED`]) and a refusal's data
/// (#9345): a link before is told [`NOT_STARTED`] in their place, with no data.
pub const KNOWS_TYPED_REFUSALS: Version = Version {
    major: 1,
    minor: 109,
};

/// The version whose host reads a start's forge route ([`StartProgram::forge`], #8734): a host
/// before ignores it.
pub const CARRIES_FORGE_ROUTE: Version = Version {
    major: 1,
    minor: 107,
};

/// **The variable a chat's launch carries its start policy in** (`purlis_core::enforcement::ENV`,
/// #7729): the host keeps its last value in the launch as the chat's start policy
/// ([`HeldProgram::start_policy`]).
pub const START_POLICY_ENV: &str = "PURLIS_POLICY";

/// **A launch's start policy**: the last `START_POLICY_ENV` it sets, as a later one of a name wins
/// ([`Launch::set`]). None where it sets none.
pub fn start_policy_of(launch: &Launch) -> Option<String> {
    launch
        .set
        .iter()
        .rev()
        .find(|(name, _)| name == START_POLICY_ENV)
        .map(|(_, value)| value.clone())
}

/// The version that first keeps the window's notes of the programs it relays to another host
/// (#3380): no note of a runner's browser is sent to a host before.
pub const KNOWS_RELAYED_NOTES: Version = Version {
    major: 1,
    minor: 102,
};

/// The version that first names the heads it holds of a repository (`heads_held`, #7866): a
/// window asks none of a host before.
pub const KNOWS_HEADS_HELD: Version = Version {
    major: 1,
    minor: 100,
};

/// The version that first starts a chat only where its profile's settings are as they were kept
/// ([`StartProgram::profile_held`], #7863): a desktop skips no keep before a start on a host
/// before.
pub const KNOWS_PROFILE_HELD: Version = Version {
    major: 1,
    minor: 99,
};

/// The version that first hibernates a chat's program ([`Command::Hibernate`], #7630): none is
/// asked of a host before.
pub const KNOWS_HIBERNATE: Version = Version {
    major: 1,
    minor: 96,
};

/// The version that first hears [`FileRead::Kept`] (#7064): a window before it hears
/// [`FileRead::NotThere`] for such a file.
pub const KNOWS_KEPT_FILES: Version = Version {
    major: 1,
    minor: 97,
};

/// The version that first lists a browser's pages and downloads to its views and takes the
/// person's pick of a page to watch (#6989, #6990): none is sent to a host before.
pub const KNOWS_PAGES_LISTED: Version = Version {
    major: 1,
    minor: 91,
};

/// The version that first links again when the window asks (`link_now`, #7134): none is sent
/// to a host before.
pub const KNOWS_LINK_NOW: Version = Version {
    major: 1,
    minor: 92,
};

/// The version that first tells a browser's views what its page is and takes the person's
/// steps through its history (#6938): none is sent to a host before.
pub const KNOWS_PAGES_SHOWN: Version = Version {
    major: 1,
    minor: 90,
};

/// The largest file [`Command::ReadFile`] reads (1.93): what the light editor draws.
pub const MOST_FILE_READ: u64 = 2 * 1024 * 1024;

/// The most bytes one [`Answer::File`] carries (1.93), so its frame, base64 and all, stays well
/// inside [`crate::link::MOST_CONTROL_FRAME_BYTES`].
pub const MOST_FILE_PIECE: u64 = 512 * 1024;

/// The version that first takes a block's Allow next time · once ([`ReachChange::AllowNext`],
/// T1-34): none is sent to a host before.
pub const KNOWS_ALLOW_NEXT: Version = Version {
    major: 1,
    minor: 88,
};

/// The version that first gives up a held connection the chat moved on from
/// ([`ReachChange::GiveUp`], R-290): none is sent to a host before.
pub const KNOWS_GIVE_UP: Version = Version {
    major: 1,
    minor: 87,
};

/// The version that first starts a login's sign-in where the chat named it
/// ([`crate::browsing::LogIn::start`], #6291): no login with a start is sent to a host before.
pub const KNOWS_LOGIN_START: Version = Version {
    major: 1,
    minor: 86,
};

/// The version that first holds a confinement's live asks open while the person is Quiet
/// ([`ReachChange::HoldAsksOpen`], #6007): none is sent to a host before.
pub const KNOWS_HOLD_ASKS_OPEN: Version = Version {
    major: 1,
    minor: 84,
};

/// The version that first holds a chat's program still ([`Command::Hold`], #6015): none is asked
/// of a host before.
pub const KNOWS_HOLD: Version = Version {
    major: 1,
    minor: 85,
};

/// The version that first notes a chat's strays ([`Command::NoteStrays`], #5806): none is
/// asked of a host before.
pub const KNOWS_NOTE_STRAYS: Version = Version {
    major: 1,
    minor: 80,
};

/// The version that first signs a profile in over the desktop's link to its runner
/// ([`Command::StartSignIn`]): none is asked of a host before.
pub const KNOWS_SIGN_IN_OVER_THE_LINK: Version = Version {
    major: 1,
    minor: 79,
};

/// The version that first records its chats' turns, gives them with its code and undoes one
/// (#5427): no turn is asked of a host before, nor an undo sent to one.
pub const KNOWS_TURNS: Version = Version {
    major: 1,
    minor: 78,
};

/// The version that first starts every login clean on its own site (#5272): no login is sent to
/// a host before.
pub const KNOWS_CLEAN_LOGINS: Version = Version {
    major: 1,
    minor: 75,
};

/// The version a fill is first sent to, the first certain to hold a page's related windows and to
/// keep what is filled from the chat as this one does. No fill is sent to a host before, nor a
/// field read for one, by a window or by a host that relays to a runner.
pub const KNOWS_FILLS_KEPT_OUT: Version = Version {
    major: 1,
    minor: 75,
};

/// The version that first fills a secret into a field (#5115).
pub const KNOWS_SECRET_FILL: Version = Version {
    major: 1,
    minor: 72,
};

/// The version that first says whether a page asks to sign in (#5121): not asked of a host before.
pub const KNOWS_ASKS_TO_SIGN_IN: Version = Version {
    major: 1,
    minor: 73,
};

/// The version that is first told a runner's programs are not known (#4684).
pub const KNOWS_PROGRAMS_NOT_KNOWN: Version = Version {
    major: 1,
    minor: 68,
};

/// The version that first fills a login on its form's origin and follows a page to its form
/// (#4995): a login with a `form` is sent to no host before it.
pub const KNOWS_LOGIN_FORMS: Version = Version {
    major: 1,
    minor: 70,
};

/// The version that first answers `repos_held` (#4569).
pub const KNOWS_REPOS_HELD: Version = Version {
    major: 1,
    minor: 69,
};

/// The version that first answers `programs_of` on a link between hosts (#4271).
pub const KNOWS_PROGRAMS_RELAYED: Version = Version {
    major: 1,
    minor: 67,
};

/// The version that first holds a send of code to what its desktop gives it (spec #4275).
pub const KNOWS_CODE_HELD: Version = Version {
    major: 1,
    minor: 65,
};

/// The version that first keeps a profile's user-scope MCP servers (#3846).
pub const KNOWS_PROFILE_MCP_SERVERS: Version = Version {
    major: 1,
    minor: 66,
};

/// The version that first stages a profile's settings up to a pool's limit (spec #4275).
pub const KNOWS_LARGER_PROFILE_SETTINGS: Version = Version {
    major: 1,
    minor: 64,
};

/// The version that first runs a grade a terminal asked for (SK-61, #3241).
pub const KNOWS_GRADE_ASKS: Version = Version {
    major: 1,
    minor: 63,
};

/// The version that first says which settings files it holds and keeps only what changed (#4088).
pub const KNOWS_SETTINGS_HELD: Version = Version {
    major: 1,
    minor: 61,
};

/// The version that first hands a sign-in's redirect to a login on a runner (#4044).
pub const KNOWS_SIGN_IN_REDIRECT: Version = Version {
    major: 1,
    minor: 59,
};

/// The version that first answers `relay_to` with the runner the link reached (#3417).
pub const KNOWS_RELAYED_TO: Version = Version {
    major: 1,
    minor: 48,
};

/// The version that first moves a chat's work tree and conversation (#2048): the window moves
/// no chat to or from a host before it.
pub const MOVES_CHATS: Version = Version {
    major: 1,
    minor: 44,
};

/// The version that first pushes a host's own event log to a link that asks with a cursor for its
/// device, and answers `log_end` (#3393).
pub const KNOWS_EVENT_LOG: Version = Version {
    major: 1,
    minor: 41,
};

/// The version that first keeps a desktop's profile on a runner (#2049).
pub const KNOWS_KEEP_PROFILE: Version = Version {
    major: 1,
    minor: 43,
};

/// The version that first keeps a profile's settings on a runner (#3448): a runner before it
/// ignores [`ProfileToKeep::settings`], so the desktop sends them only to one of this version or
/// later.
pub const KNOWS_PROFILE_SETTINGS: Version = Version {
    major: 1,
    minor: 50,
};

/// The version that first takes a profile's settings in batches (#4081): a runner before it is
/// sent what one `keep_profile` carries, or refused in words.
pub const KNOWS_SETTINGS_IN_BATCHES: Version = Version {
    major: 1,
    minor: 56,
};

/// The version that first answers the clones it holds in a workspace (#3811): the window asks
/// no host before it, and a clone such a runner made stays there at a move.
pub const KNOWS_CLONES_OF: Version = Version {
    major: 1,
    minor: 51,
};

/// The version that first says where each clone it holds came from (#3985): a host sends
/// [`Answer::Clones`]'s `origins` only to a link of this version or later.
pub const KNOWS_CLONE_ORIGINS: Version = Version {
    major: 1,
    minor: 54,
};

/// The version that first forgets a desktop's profile on a runner (#4047): the desktop asks no
/// runner before it, where the profile stays kept.
pub const KNOWS_FORGET_PROFILE: Version = Version {
    major: 1,
    minor: 52,
};

/// The version that first answers the profiles a runner keeps for its desktop (#4060): the
/// desktop asks no runner before it.
pub const KNOWS_KEPT_PROFILES: Version = Version {
    major: 1,
    minor: 57,
};

/// The version that first knows browsers relayed for a window (#2050): a runner before it refuses
/// a browser from `remote-link`, so a relaying host sends one on, and a login's values, only to
/// a runner of this version or later.
pub const KNOWS_RELAYED_BROWSERS: Version = Version {
    major: 1,
    minor: 38,
};

/// The version that first answers a held project's browsers to `programs_of` and keeps a note
/// of each program for the window (#2025).
pub const KNOWS_BROWSERS_TAKEN_BACK: Version = Version {
    major: 1,
    minor: 39,
};

/// **What the window keeps of a program in its host** (1.39, #2025): the window's own words, as
/// JSON, which the host keeps beside the program and never reads, and answers back to
/// `programs_of`. At most [`ProgramNote::MOST`] bytes: one past it is refused [`TOO_LARGE`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ProgramNote(pub serde_json::Value);

impl ProgramNote {
    /// The most bytes a note is, as JSON.
    pub const MOST: usize = 16 * 1024;

    /// How many bytes it is, as JSON.
    pub fn bytes(&self) -> usize {
        serde_json::to_vec(&self.0).map_or(usize::MAX, |bytes| bytes.len())
    }

    /// Whether it is within [`Self::MOST`].
    pub fn fits(&self) -> bool {
        self.bytes() <= Self::MOST
    }
}

/// The version that first knows a browser engine's download (#2207): no link before it is
/// pushed [`Pushed::EngineDownload`].
pub const KNOWS_ENGINE_DOWNLOADS: Version = Version {
    major: 1,
    minor: 37,
};

/// What a client offers and a host answers with: this version, and from the second major on,
/// the major before it too (N−1).
pub fn speaks() -> Speaks {
    Speaks::new([VERSION])
}

/// Every command word this version knows: [`Command::WORDS`].
pub const COMMANDS: &[&str] = Command::WORDS;

/// Gives an enum its wire words from ONE list: `word()`, an exhaustive `match`, so a variant
/// added without a word does not compile, and `WORDS`, every word in the same order. The words
/// are what serde writes (`rename_all = "snake_case"`), and a test holds the two to each other
/// over every recorded frame.
macro_rules! wire_words {
    ($ty:ident { $($variant:ident => $word:literal),* $(,)? }) => {
        impl $ty {
            /// Every word this version says for this kind of frame.
            pub const WORDS: &'static [&'static str] = &[$($word),*];

            /// This variant's word on the wire.
            pub fn word(&self) -> &'static str {
                match self {
                    $($ty::$variant { .. } => $word,)*
                }
            }
        }
    };
}

/// A command this host does not know: a newer client's, which it can do without.
pub const UNKNOWN_COMMAND: &str = "unknown_command";
/// A command this host knows, sent in a shape it cannot read.
pub const MALFORMED: &str = "malformed";
/// The chat named is not one the host holds.
pub const NO_SUCH_CHAT: &str = "no_such_chat";
/// The project named is not one the host holds.
pub const NO_SUCH_PROJECT: &str = "no_such_project";
/// The link's scope may not do this (FD-27); or a chat's confinement planned on another machine
/// asks for a folder or a service of this one that is not the project's own here (1.4, #2445),
/// for a reason its `why` gives.
pub const NOT_ALLOWED: &str = "not_allowed";
/// **Why a start on a link relayed to a draining runner is refused** (#2865): nothing started, and
/// the window, which knows these words, starts it again on a link to the pool's runner now.
pub const A_DRAINING_RUNNER_STARTS_NONE: &str = "this runner is being replaced by one of this \
     desktop's version: it keeps its chats until they end, and new chats start on its pool's runner";
/// The host cannot carry this out now, for a reason its `why` gives (1.2): a start the host
/// cannot compose, or a program it could not run.
pub const NOT_STARTED: &str = "not_started";
/// Every agent is stopped by the kill switch, and nothing starts until the window re-arms it
/// (1.5, ADR 0071); or a re-arm that could not be kept, so every agent stays stopped.
pub const STOPPED: &str = "stopped";
/// The host keeps no event log, or could not write this in it durably, for a reason its `why`
/// gives (1.8): what the window asked recorded is not, and the act it records does not go on.
pub const NOT_RECORDED: &str = "not_recorded";
/// A browser's driver refused an act, or could not tell whether it acted (1.11): its `why` is
/// the driver's sentence, which says what to do.
pub const BROWSER_REFUSED: &str = "browser_refused";
/// The browser an act was for has ended: stopped, closed, or its engine ended (1.11). Nothing
/// was done; a new browser is opened for the next act.
pub const BROWSER_ENDED: &str = "browser_ended";
/// The person's input, or a size, for a browser they have not taken over (1.14): nothing reached
/// the page.
pub const NOT_DRIVING: &str = "not_driving";
/// The person's input was aimed at a page or document the browser no longer shows (1.14): it was
/// dropped, and nothing reached the page.
pub const INPUT_MISSED: &str = "input_missed";

/// What the host would answer is more than one answer carries, for a reason its `why` gives
/// (1.13): a held project's kept board too large to hand over whole.
pub const TOO_LARGE: &str = "too_large";

/// The device runs as many browsers as its budget already (1.32, #2611): the host counts
/// every browser it runs, whoever started it, and starts no more. Its `why` names the budget.
pub const DEVICE_FULL: &str = "device_full";

/// The runner a relaying host links to answered with another key than the one pinned at its
/// pairing (1.33, #2679): nothing was sent to it, and it is not linked until the person removes
/// it and adds it anew.
pub const KEY_CHANGED: &str = "key_changed";

/// The browser's engine cannot make its sandbox on the host's machine, and purlis never runs it
/// without (1.36, #2899): nothing started. Its `why` says so in the binary's words.
pub const NO_ENGINE_SANDBOX: &str = "no_engine_sandbox";

/// What the programs of the host a relay links to are is not known (1.68, #4684): a runner
/// before 1.67 is not asked `programs_of` over a link between hosts. Not that it runs none, so
/// nothing is settled as gone on it. Its `why` names the runner's version. Only a relay says it, of
/// a runner it did not ask: a runner's own refusal in these words reaches the window as
/// [`NOT_ALLOWED`].
pub const PROGRAMS_NOT_KNOWN: &str = "programs_not_known";

/// A login's site was cleared, and its form didn't appear on the load after (1.75, #5272): nothing
/// was filled, and a browser that has held nothing may show it where this one, held to the login,
/// can't. Its `why` says so.
pub const NO_LOGIN_FORM_ON_CLEAN_LOAD: &str = "no_login_form_on_clean_load";

/// A login was refused before it ran (1.76, #5251): nothing was opened, cleared or filled in the
/// browser, and what it held is as it was. Its `why` says why, and what to do.
pub const LOGIN_NOT_RUN: &str = "login_not_run";

/// What a runner holds of the profile a start names is not what the start says it was last kept
/// with (1.99, #7863, [`StartProgram::profile_held`]): a settings file there changed, came or went
/// since. Nothing was started. Its desktop keeps the profile again, which puts its settings back,
/// and starts the chat after.
pub const PROFILE_CHANGED: &str = "profile_changed";

/// A host that relays a command to another host has no answer to it (1.101, #3833): the link to
/// that host ended before the answer came, what came was no answer to it, or a start handed to
/// the link ran past its limit unanswered. The command may have reached that host and been
/// carried out there: a start refused so may have run, which the window counts as one that did,
/// never as [`NOT_STARTED`]. Its `why` says what the relay saw. Only a relay says it, of a command
/// it handed on, whatever the command; the other host's own refusal is passed on as it said it.
pub const NOT_ANSWERED: &str = "not_answered";

/// A runner's host has no room for a send of code (1.109, #9345): what it would keep of it is
/// more than its disk has free. Its data says how many bytes the send needs and how many are
/// free ([`RefusalData::needs`], [`RefusalData::free`]), where it could measure them. Nothing was
/// taken, and sending it again finds no more room.
///
/// From 1.140 a chat's start may be refused it too, with nothing started, and the runner has made
/// what room it could first (#10752): its data then names what holds the disk
/// ([`RefusalData::holders`]).
pub const NO_ROOM: &str = "no_room";

/// A send of code ended short of the length its client named (1.109, #9345,
/// [`CodeHeld::bytes`]): its stream ended first, as one the window gave up on does. Nothing was
/// taken.
pub const CAME_SHORT: &str = "came_short";

/// A transfer of code ran past the time it was held to (1.109, #9345, [`CodeHeld::within_secs`]),
/// and was given up. Nothing was taken.
pub const OUT_OF_TIME: &str = "out_of_time";

/// A based send of code names a base the runner does not hold (1.109, #9345): a commit its
/// bundle needs is not there, or one is and the objects under it are not
/// ([`RefusalData::reason`], [`RefusalReason::Prerequisite`] or [`RefusalReason::Objects`]), told by
/// the commits it names ([`RefusalData::oids`]). So is a commit a ref names that no bundle carried,
/// where the runner does not hold it with its history (#10463). The one refusal a send made again
/// whole mends.
pub const MISSING_BASE: &str = "missing_base";

/// No phone watches the screen a window shows any more ([`Command::PhoneScreen`], 1.124, #9918),
/// or follows the conversation it sends ([`Command::PhoneConversation`], 1.127, #10351).
pub const NOT_WATCHED: &str = "not_watched";

/// A relaying host's link to the other host is down, and it is linking again (1.109, #9345):
/// nothing was sent on. A link that stopped is [`LINK_STOPPED`].
pub const NOT_LINKED: &str = "not_linked";

/// A relaying host's link to the other host stopped, and is not linked again on its own (1.109,
/// #9345): nothing was sent on. Its data names why ([`RefusalData::reason`]): the runner is
/// gone, its machine presented another host key, or its machine refused
/// ([`RefusalReason::Gone`], [`RefusalReason::HostKeyChanged`], [`RefusalReason::Refused`]). A key
/// that changed keeps its own [`KEY_CHANGED`].
pub const LINK_STOPPED: &str = "link_stopped";

/// Another send of code holds this repository on the runner (1.110, #9352): a take of it is
/// running, so this `take_code` or `heads_held`, which said it `waits`, was refused at once and
/// nothing was taken. Its data names the running send where that send named itself
/// ([`RefusalData::send_id`]). Said only to a link of [`KNOWS_BUSY`] or later.
pub const BUSY: &str = "busy";

/// A forge fetch brought more than the bytes it was given (1.113, #9362, [`Command::FetchForge`]'s
/// `most_bytes`): the runner ended it and removed what it was bringing. Unlike [`TOO_LARGE`], no
/// larger limit is offered: the window sends that code over the link instead (D4 of #9337).
pub const OVER_SIZE: &str = "over_size";

/// A send of code that goes on from somewhere else than where the runner's partial ends (1.114,
/// #9353, [`CodeHeld::from`]): refused before a byte is asked for, with how many the runner
/// holds ([`RefusalData::bytes_held`], none of an id it does not hold). Said only to a link of
/// [`KNOWS_RESUME`] or later.
pub const WRONG_OFFSET: &str = "wrong_offset";

/// The host does not stand down ([`Command::StandDown`], 1.128, #10478): something is in it that
/// would end with it, and nothing was changed.
pub const IN_USE: &str = "in_use";

/// The codes of 1.109 that split [`NOT_STARTED`] ([`KNOWS_TYPED_REFUSALS`]): a link before is
/// told [`NOT_STARTED`] in their place.
pub const TYPED_REFUSALS: &[&str] = &[
    NO_ROOM,
    CAME_SHORT,
    OUT_OF_TIME,
    MISSING_BASE,
    NOT_LINKED,
    LINK_STOPPED,
];

/// Every refusal code this version says. A later minor may add one; a client treats one it
/// does not know as a refusal and shows its `why`.
pub const REFUSALS: &[&str] = &[
    UNKNOWN_COMMAND,
    MALFORMED,
    NO_SUCH_CHAT,
    NO_SUCH_PROJECT,
    NOT_ALLOWED,
    NOT_STARTED,
    STOPPED,
    NOT_RECORDED,
    BROWSER_REFUSED,
    BROWSER_ENDED,
    NO_LOGIN_FORM_ON_CLEAN_LOAD,
    LOGIN_NOT_RUN,
    TOO_LARGE,
    NOT_DRIVING,
    INPUT_MISSED,
    DEVICE_FULL,
    KEY_CHANGED,
    NO_ENGINE_SANDBOX,
    PROGRAMS_NOT_KNOWN,
    PROFILE_CHANGED,
    NOT_ANSWERED,
    NO_ROOM,
    CAME_SHORT,
    OUT_OF_TIME,
    MISSING_BASE,
    NOT_LINKED,
    LINK_STOPPED,
    BUSY,
    OVER_SIZE,
    WRONG_OFFSET,
    NOT_WATCHED,
    IN_USE,
];

/// **Whose bytes a [`Command::Write`] types into a chat** (#10601): what the host follows a
/// chat's prompt by. It changes nothing of what is typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Whose {
    /// The person's keys or paste, from the chat's pane.
    Person,
    /// The person's too, kept while the chat could not take them and typed as it wakes.
    PersonAsItWoke,
    /// The terminal's own answer to its program, or a mouse report: no key at all.
    Terminal,
    /// A line purlis sends, or a key such as an interrupt.
    Purlis,
    /// Text purlis puts in the prompt, for the person to send.
    PurlisPutThere,
    /// A word of a later minor this one does not know: nobody's, as far as this end can say.
    #[serde(other)]
    Unknown,
}

/// **What a chat's prompt holds, as the host that types into it knows** (1.138, #10601): never the
/// words, nor who typed them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PromptHolds {
    /// Nothing: the host followed every key since the chat's program started.
    Nothing,
    /// Something that was not sent, for certain.
    Something,
    /// The host can't say. So is a word of a later minor.
    #[serde(other)]
    NotKnown,
}

/// A command, as the client sends it. Unknown fields are ignored, so a later minor may add
/// some; those of an answer's `once` alone are refused ([`AnswerOnce`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum Command {
    /// The chats the host holds.
    List,
    /// 1.0's word for [`Command::AttachView`] of kind [`ViewKind::Terminal`]. Never reaches a
    /// [`Host`].
    Attach { chat: String },
    /// 1.0's word for [`Command::DetachView`]. Never reaches a [`Host`].
    Detach { chat: String, view: u32 },
    /// Bytes typed into a chat's terminal, as they are: text, or a mouse report that is not
    /// text at all.
    Write {
        chat: String,
        #[serde(with = "base64_bytes")]
        bytes: Vec<u8>,
        /// Whose they are, where the client says.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        whose: Option<Whose>,
    },
    /// **Whether chat `chat`'s prompt is empty** (1.138, #10601), as the host followed the keys
    /// typed into it. Answered [`Answer::Prompt`]. The window's alone, of a chat in a project its
    /// link holds ([`crate::grants::Power::Board`]), and never relayed.
    PromptOf { project: String, chat: String },
    /// **`bytes`, a line of purlis's, typed into chat `chat` only where its prompt is empty**
    /// (1.138, #10601): asked and typed in one step, so no other link's key comes between.
    /// `known_empty` says the window followed the chat's keys from its start and knows of nothing
    /// there: the line is then kept out only where the host knows that something is
    /// ([`PromptHolds::Something`]). Without it, it is typed only where the host knows that nothing
    /// is. Answered [`Answer::TypedIfEmpty`]. The window's alone, as [`Command::PromptOf`] is.
    TypeIfEmpty {
        project: String,
        chat: String,
        #[serde(with = "base64_bytes")]
        bytes: Vec<u8>,
        known_empty: bool,
    },
    /// A chat's terminal has a new size.
    Resize { chat: String, cols: u16, rows: u16 },
    /// The answer to one of a chat's asks (a needs-you). Only a human scope answers one
    /// (`local-ui` and `approval`), and an ask that elicits a secret only `local-ui`
    /// ([`crate::grants`]). **It lands once** (1.115, #9756): `chat` is the chat's number in the
    /// project `once` names, `answer` the id of the choice, and the host answers
    /// [`Answer::AskAnswered`], the same to every retry of one `once`. One without `once` is
    /// refused [`NO_SUCH_CHAT`], as by every host before 1.115.
    Answer {
        chat: String,
        ask: String,
        answer: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        once: Option<Box<AnswerOnce>>,
    },
    /// **Every permission ask open in `project`, as the window shows it** (1.115, #9756), for the
    /// host to hold in place of those this link gave before: answered [`Answer::AsksHeld`], and
    /// refused [`TOO_LARGE`] past [`crate::asks::MOST_HELD_OF_A_PROJECT`] or
    /// [`crate::asks::MOST_BYTES_OF_A_PROJECT`]. The host lets go of them as the link ends. The
    /// window's alone, on its own host ([`crate::grants::Power::HoldAsks`]).
    HoldAsks {
        project: String,
        asks: Vec<AskShown>,
    },
    /// **The window carried out, or could not, the answer the host handed it** as `question`
    /// ([`Pushed::CarryAnswer`], 1.115). Answered [`Answer::Done`], also where nobody waits for
    /// it any more.
    AnswerCarried { question: u64, outcome: AskOutcome },
    /// **The window took, or could not take, the message the host handed it** as `question`
    /// ([`Pushed::DeliverMessage`], 1.117, #9764): [`AskOutcome::Done`] once it is kept for the
    /// chat's next turn. Answered [`Answer::Done`], also where nobody waits for it any more.
    MessageDelivered { question: u64, outcome: AskOutcome },
    /// **What a paired phone's screens show of `project`** (1.119, #9913), as the window has it
    /// now: it replaces what was given before. The window's alone, on its own host. Answered
    /// [`Answer::Done`].
    PhoneSummary {
        project: String,
        summary: crate::phones::PhoneSummary,
    },
    /// **The window's answer to the phone's read the host handed it** as `question`
    /// ([`Pushed::ReadForAPhone`], 1.119, #9913). Answered [`Answer::Done`], also where nobody
    /// waits for it any more.
    PhoneRead {
        question: u64,
        read: crate::phones::PhoneRead,
    },
    /// **The screen a phone watches, as the window shows it now** ([`Pushed::WatchForAPhone`],
    /// 1.124, #9918): in place of the one before. Answered [`Answer::Done`], or refused with
    /// [`NOT_WATCHED`] where no phone watches it any more, so the window shows it no longer.
    PhoneScreen {
        watch: u64,
        screen: crate::phones::PhoneScreen,
    },
    /// **What moved in the conversation a phone follows** ([`Pushed::FollowForAPhone`], 1.127,
    /// #10351), one batch at a time: answered [`Answer::Done`] once the phone's link has taken it or
    /// another took its place, and at once where it says that nothing moved. Refused with
    /// [`NOT_WATCHED`] where no phone follows it any more, so the window sends no more.
    PhoneConversation {
        follow: u64,
        shown: crate::phones::PhoneConversation,
    },
    /// **This window learned a value to mask** (1.127, #10351): what phones were sent of
    /// conversations before may show it, so each lets go of those it keeps. Answered
    /// [`Answer::Done`].
    ForgetPhoneConversations {},
    /// **The window kept, or could not keep, the phone's mark the host handed it** as `question`
    /// ([`Pushed::MarkForAPhone`], 1.120, #9757): [`AskOutcome::Done`] once it is in the project's
    /// records. Answered [`Answer::Done`], also where nobody waits for it any more.
    PhoneMarked { question: u64, outcome: AskOutcome },
    /// **The window started, or did not start, the chat the host handed it** as `question`
    /// ([`Pushed::StartForAPhone`], 1.126, #9914): [`AskOutcome::Done`] once it runs, with its
    /// number in its project. Answered [`Answer::Done`], also where nobody waits for it any more.
    ///
    /// It names the `action` it was handed, so a window whose link ended before it could say this
    /// says it on its next one.
    PhoneStarted {
        question: u64,
        action: String,
        outcome: AskOutcome,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        chat: Option<u32>,
    },
    /// **Follow the asks the host holds** (1.115, #9756), on a link that subscribed: the changes
    /// after the cursor `since`, or, without one or where the host cannot continue from it, a new
    /// snapshot, each pushed in order on the link's subscription ([`Pushed::Asks`],
    /// [`Pushed::AskChanged`]), then each change as it is made. Answered [`Answer::Done`]. It ends
    /// with the subscription, and a client that subscribes again follows again.
    FollowAsks {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        since: Option<AskCursor>,
    },
    /// **The phones paired with this host** (1.116, #9758): answered [`Answer::Phones`]. The
    /// window's and a terminal's ([`crate::grants::Power::Phones`]).
    Phones,
    /// **Take the phone `device` out of those paired** (1.116, #9758, ADR 0136 §8): its record is
    /// deleted durably, then each of its links ends, and nothing it asked for and that has not
    /// been done yet is done. Answered [`Answer::Done`], also where no such phone is paired any
    /// more, and refused [`NOT_RECORDED`] where the record could not be deleted, with the phone
    /// still paired.
    RemovePhone { device: String },
    /// **Turn the route phones come in on on or off** (1.116, #9759, ADR 0136 §5), on the network
    /// `network` ([`crate::phones::NetworkShown::id`]) and the port `port` where they are given,
    /// and on those it has where they are not. Off, nothing listens and every phone's link ends.
    /// Answered [`Answer::Done`] once it is written down; how it then stands is said with the
    /// phones ([`Command::Phones`]). The window's alone ([`crate::grants::Power::LetPhonesIn`]).
    SetRoute {
        on: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        network: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        port: Option<u16>,
    },
    /// **Make a pairing code** (1.116, #9760, ADR 0136 §4), which one phone may use, once, within
    /// two minutes: answered [`Answer::PairingCode`] once the route listens. It ends the code
    /// before it, and the pairing that waits. Refused [`NOT_STARTED`] while the route is off or
    /// listens on nothing. The window's alone ([`crate::grants::Power::LetPhonesIn`]).
    PairPhone,
    /// **Pair the phone that waits, where it shows `number`** (1.116, #9760). Its record is
    /// written durably before it is told. Answered [`Answer::Done`], or refused
    /// [`NOT_STARTED`], with nobody paired: a wrong number ends the pairing.
    ConfirmPhone { number: String },
    /// **End the live code, or the pairing that waits** (1.116, #9760). Answered [`Answer::Done`],
    /// also where there is none.
    CancelPairing,
    /// **Settle the new key `key` that the phone `device` waits with** (1.129, ADR 0136 as amended
    /// 2026-12-26): where `use_it`, the phone approves with it from now on and its old key is
    /// refused, and otherwise it is dropped and the old one stands. `key` is its hash, as the list
    /// had it. Answered [`Answer::Done`] once it is written durably, and refused [`NOT_STARTED`]
    /// where that phone waits with no such key any more. The window's alone
    /// ([`crate::grants::Power::LetPhonesIn`]).
    SettlePhoneKey {
        device: String,
        key: String,
        use_it: bool,
    },
    /// End a chat's program and everything it started. The hosted program stays, with its last
    /// screen, until it is closed ([`Command::Close`]).
    Stop { chat: String },
    /// 1.0's word for [`Command::StartProgram`] of kind [`ProgramKind::Harness`], answered with
    /// [`Answer::Started`]. Never reaches a [`Host`].
    Start(Start),
    /// Start a hosted program of a kind, and answer [`Answer::ProgramStarted`] with its id.
    /// Boxed: the full start is the largest command by far.
    StartProgram(Box<StartProgram>),
    /// Open a view of `kind` on a hosted program: the host opens a stream for it
    /// ([`crate::view::Views::open`]), whose snapshot then live bytes follow, and answers
    /// [`Answer::Attached`] with the view's `kind`. A browser view is also given its `role` and
    /// the most frames a second it wants (1.6); a terminal view takes neither. **A terminal
    /// view may be given `history`** (1.71, #4742): the most lines of history its snapshot
    /// draws above the screen, the newest, and each snapshot it is attached again with after
    /// falling behind. Left out, or to another kind, it draws all of them.
    AttachView {
        program: String,
        kind: ViewKind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        role: Option<ViewRole>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rate: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        history: Option<u32>,
    },
    /// Close a view the client attached. The program keeps running.
    DetachView { program: String, view: u32 },
    /// Every event after `since`, then each as it is written ([`Pushed`]): ADR 0066's
    /// `subscribe(since)`. **The host's own event log is pushed from its device's cursor**
    /// (1.41, #3393): to a link that may read it ([`crate::grants::Power::EventLog`]) and whose
    /// `since` names the host's device ([`Command::LogEnd`] says which), each of its lines after
    /// that cursor, then each as it is written, as [`Pushed::Event`], and a gap as
    /// [`Pushed::Missed`]. A `since` that does not name it is pushed none of its log.
    Subscribe { since: Since },
    /// Stop pushing events.
    Unsubscribe,
    /// Hold a project on this host: the host may now start programs in it. A project is
    /// named by its stable id, and `project_path` says where it is on the host's machine
    /// (1.2). Left out (1.34), the host holds it where it keeps its own projects, a runner's
    /// `<data>/projects/<project id>`, made there if it is not; a host that keeps none refuses
    /// it [`NO_SUCH_PROJECT`], and an id that is not a ULID [`NOT_ALLOWED`].
    HoldProject {
        project: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        project_path: String,
    },
    /// Let go of a project this link held (1.2). What runs in it runs on until it is closed.
    LetGoOfProject { project: String },
    /// End a hosted program and everything it started, and forget it: its views end, and it is
    /// no longer listed (1.2). [`Command::Stop`] ends the program and keeps it.
    Close { program: String },
    /// Whether a hosted program is ready to be typed at, as its terminal and the clock say it,
    /// never what it wrote (1.2): answered [`Answer::Readiness`].
    Readiness { program: String },
    /// Deal the next number in a held project, for a chat about to be started with it: one no
    /// chat of the project has had, so a client may name the chat by it first (1.3). Answered
    /// [`Answer::Dealt`].
    Deal { project: String },
    /// The numbers up to `dealt` went out in a held project before this host dealt any, so none
    /// of them is dealt again (1.3).
    DealtAlready { project: String, dealt: u32 },
    /// The reply to the line a held project's hooks wrote that the host pushed as `heard`
    /// ([`Pushed::Heard`]): what the window answered it with, in the shape the line's kind takes
    /// (1.3).
    ReplyHeard {
        project: String,
        heard: u64,
        reply: serde_json::Value,
    },
    /// Save a held project from now on: the host runs its watcher and its auto-save, as the
    /// project's settings say, until [`Command::StopSaving`] or the host ends (1.7). A link
    /// that ends does not stop it, so the project goes on being saved while the window is
    /// gone. A project the host already saves is not saved twice. Each look that did something
    /// is pushed as [`Pushed::Saving`].
    StartSaving { project: String },
    /// Stop saving a project, and answer once its auto-save has been told to stop (1.7).
    StopSaving { project: String },
    /// Fetch what came in for a project the host saves, unless it fetched a moment ago: the
    /// window came back into focus (1.7).
    FetchProject { project: String },
    /// The window's answer to [`Pushed::WhoIsMidTurn`] (1.7): the chats mid-turn that could be
    /// writing the workspace, by the names the window shows, or none said where the window
    /// cannot tell, which the host takes as every chat it runs there.
    MidTurn {
        question: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        chats: Option<Vec<String>>,
    },
    /// A move the window made of chat `chat` on its copy of a held project's kept board, for the
    /// host to make on the kept board too, in the order the window made them (1.10): `moved` is
    /// the move as the core says it. Answered once made.
    BoardMoved {
        project: String,
        chat: u32,
        moved: serde_json::Value,
    },
    /// **What the window knows of a held project's chats that its host answers them from** (1.130,
    /// #10617): `facts` is what changed, as the core says it, in the order the window told it.
    /// Answered [`Answer::HomeHolds`]. The window's alone, as the board is.
    TellHome {
        project: String,
        facts: serde_json::Value,
        /// One part of what the window masks ([`KNOWS_MASKS`]), taken after `facts`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        masks: Option<GivenMasks>,
    },
    /// **Part `at` of the list `list` of what a held project's home alone masks** (1.139, #10619), which
    /// the home named in its answer to [`Self::TellHome`]. Answered [`Answer::HomeMasks`]. The window's
    /// alone, and refused to one that has not given the home its own.
    HomeMasks {
        project: String,
        list: String,
        at: usize,
    },
    /// A held project's kept board, whole (1.10): answered [`Answer::Board`].
    Board { project: String },
    /// **Open the project at `path` on the host's machine with this host as its home** (1.131,
    /// #10618): held with no window, and opened again each time the host starts. Answered
    /// [`Answer::AtHome`]. A project that must be approved first is not opened and stands
    /// [`HomeStands::Asks`]: sent again with that ask's `digest` as `approving`, it is
    /// approved as it was shown, and refused where it changed since. A device with full rights
    /// alone ([`crate::grants::Power::Home`]).
    OpenAtHome {
        path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        approving: Option<String>,
    },
    /// This host is the home of the project at `path` no more (1.131): it is not opened as the
    /// host starts again. Its chats go on, and a window that holds it holds it still.
    LeaveHome { path: String },
    /// Each project this host is the home of, and how it stands (1.131): answered
    /// [`Answer::HomeProjects`].
    HomeProjects,
    /// Start a chat's confinement, its proxy and what runs beside it, from the window's plan
    /// (1.4): answered [`Answer::Confined`]. The window's alone ([`crate::grants::Power::Confine`]).
    /// A plan from a link other than this machine's window is refused [`NOT_ALLOWED`] unless it
    /// fits this machine (#2445). Boxed: a plan lists every host a chat reaches.
    Confine(Box<Confine>),
    /// End a confinement, whether or not a program runs in it (1.4). One the host does not hold
    /// is let go of already; one the link may not act on is refused [`NO_SUCH_CHAT`] (#2444).
    LetGoOfConfinement { confinement: String },
    /// The window's answer to a confinement's live ask, or a port withdrawn from it (1.4):
    /// answered [`Answer::ReachChanged`], or refused [`NO_SUCH_CHAT`] for a confinement the
    /// link may not act on (#2444).
    ChangeReach {
        confinement: String,
        #[serde(flatten)]
        change: ReachChange,
    },
    /// What a confinement's board of live asks holds now (1.4): answered [`Answer::Reach`], or
    /// refused [`NO_SUCH_CHAT`] for a confinement the link may not act on (#2444).
    ReachOf { confinement: String },
    /// Throw the kill switch (1.5, ADR 0071): end every program the host runs, in every
    /// project, and start none until the window re-arms it. The host keeps the stop across its
    /// own restart. Answered [`Answer::KillSwitch`].
    StopAll,
    /// Let programs start again (1.5): the window's alone, on a `local-ui` link
    /// ([`crate::grants::Power::Rearm`]). Nothing that was stopped is started again. Answered
    /// [`Answer::KillSwitch`].
    Rearm,
    /// Whether every agent is stopped (1.5): answered [`Answer::KillSwitch`].
    KillSwitch,
    /// Write `entry` in the event log the host holds, durably, and answer once it is kept
    /// (1.8): one write the window decided (the run a start begins, a person's grant, a kill
    /// switch line), in the shape the binary's log reads. The window's alone
    /// ([`crate::grants::Power::Record`]), in the order it sent them.
    Record { entry: serde_json::Value },
    /// One act of a browser's (1.11, #2013), carried out by its driver: answered
    /// [`Answer::Browsed`], or refused [`BROWSER_REFUSED`] in the driver's words. `call_id` is
    /// the act's own id: a retry with the same id answers again and acts on nothing. The
    /// window's alone ([`crate::grants::Power::Browser`]).
    Browse {
        program: String,
        call_id: String,
        act: crate::browsing::Act,
        /// What the browser may reach from this act on (1.15, #2018): its chat's reach as it is
        /// now, with what the person allowed since the browser started. Absent, it reaches what
        /// it reached before.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reach: Option<crate::browsing::BrowserReach>,
    },
    /// Every program a held project still has, running or ended, that no client has closed
    /// (1.13): what a window that comes back to the host takes back. Answered
    /// [`Answer::Programs`]. The window's ([`crate::grants::Power::ProgramsOf`]), and, for a
    /// window it relays, its host's on a link between hosts, answered only what was opened for
    /// the window that link named (#4271). Each confinement it answers is named to the link that asked, which may act on it and hear it
    /// from then on (#2444).
    ProgramsOf { project: String },
    /// **Which host this is** (1.135, #10845): the name it gave itself as it started, another one
    /// each time and kept in its memory alone, so a window can tell the host it is about to send a
    /// start to from one that took its place. Answered [`Answer::ThisHost`]. The window's, as
    /// `programs_of` is ([`crate::grants::Power::ProgramsOf`]), and relayed as it is.
    WhichHost,
    /// **What the start that was to begin `run` came to** (1.135, #10845), asked by the window that
    /// sent it and had no answer. The answer names the host that gives it, for the window to hold
    /// against the one it asked [`Command::WhichHost`] before the start; the question does not say
    /// which that was. A host that says nothing started refuses that start if it comes after.
    /// Answered [`Answer::StartCameTo`]. The window's, as `programs_of` is
    /// ([`crate::grants::Power::ProgramsOf`]), and answered only of the window's own starts.
    StartCameTo { project: String, run: String },
    /// **Who is open in a held project** (1.104, H1.1): each chat program the host runs there
    /// that no client has closed, ended or not, with its chat's own id where its start named it,
    /// its number and the folder it stands in. Answered [`Answer::OpenChats`]. Asked by the
    /// window's sweeper, which judges no branch folder an open chat stands in or holds; the
    /// window's, as `programs_of` is ([`crate::grants::Power::ProgramsOf`]). A host before 1.104
    /// refuses it `unknown_command`, which the window reads as who is open not known.
    OpenChatsOf { project: String },
    /// **Who holds the machine's build slots, and who waits** (1.112, #9561): every build the
    /// host's pool holds, builds narrow past its wait, or keeps waiting, with the project its chat
    /// is in, the chat's number there, the build's label from a closed set, its place where it
    /// waits, and how long. Answered [`Answer::BuildSlots`]. A build's project is named only
    /// where the link that asks holds it. The window's, as `programs_of` is
    /// ([`crate::grants::Power::ProgramsOf`]); a link between hosts is refused it. A host
    /// before 1.112 refuses it `unknown_command`, which the window reads as no slots to show.
    BuildSlots,
    /// The window is quitting (1.13, ADR 0068 §2): the host ends every program it runs as a quit
    /// would, answers once they are gone, and stops. A window's link that ends without it is a
    /// crash, after which the host keeps its programs for the grace period. The window's alone
    /// ([`crate::grants::Power::Quit`]).
    Quit,
    /// **Stop, where nobody needs this host** (1.128, #10478): a window of another build asks, to
    /// have a host of its own build in its place. The host decides and stops in one step, so no
    /// program is ever ended by it: with any program in it (running, starting, or ended and still
    /// kept for a window to read), a project held on any link or one being saved, it refuses
    /// [`IN_USE`] and goes on. So does a host that a person runs (`purlis serve`), which no window
    /// would start again. Answered [`Answer::Done`] as it stops. The window's alone, as a quit is
    /// ([`crate::grants::Power::Quit`]).
    StandDown,
    /// The desktop on this link is removing the runner (1.25, #2525, ADR 0078 §3): the runner's
    /// host takes it out of its peers, so no later link from it is admitted, and answers
    /// [`Answer::Done`]. Only a runner's host, on the link between hosts from the desktop it is
    /// paired with, carries it out; every other host refuses it [`NOT_ALLOWED`]
    /// ([`crate::grants::Power::Unpair`]).
    Unpair,
    /// The desktop on this link has the runner keep its profile (1.43, #2049): the runner's
    /// host keeps a profile of that name in a folder of its own, made where it has none, and
    /// answers [`Answer::ProfileKept`] with whether its harness says it is signed in there.
    /// Nothing of the desktop's profile folder, sign-in or settings is in it. Only a runner's
    /// host, on the link between hosts from the desktop it is paired with, carries it out;
    /// every other host refuses it [`NOT_ALLOWED`] ([`crate::grants::Power::KeepProfile`]).
    KeepProfile(ProfileToKeep),
    /// The desktop on this link has the runner forget its profile `name` (1.52, #4047): the
    /// runner's host forgets the profile it keeps for that desktop, with its folder and so its
    /// sign-in there, and answers [`Answer::Done`]; one it does not keep for that desktop,
    /// one of its own or another desktop's included, is nothing and stays as it is (from 1.57,
    /// #4060; refused before). Carried out and refused as
    /// [`Command::KeepProfile`] is ([`crate::grants::Power::KeepProfile`]).
    ForgetProfile { name: String },
    /// Part of a profile's settings, held on this link for the [`Command::KeepProfile`] that
    /// keeps them all (1.56, #4081). Answers [`Answer::Done`]. As `keep_profile`, the paired
    /// desktop's alone, on its own link.
    StageProfileSettings(SettingsBatch),
    /// The desktop on this link asks which settings files the runner holds of its profile
    /// `profile`, with a digest of each (1.61, #4088): those whose paths sort after `after`,
    /// answered [`Answer::SettingsHeld`]. A profile the runner does not keep for that desktop
    /// holds none. Carried out and refused as [`Command::KeepProfile`] is
    /// ([`crate::grants::Power::KeepProfile`]).
    SettingsHeld {
        profile: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after: Option<String>,
    },
    /// The desktop on this link asks which of its profiles the runner keeps (1.57, #4060): the
    /// runner's host answers [`Answer::Profiles`] with the name of each profile it keeps for
    /// that desktop, never one of its own or another desktop's. Carried out and refused as
    /// [`Command::KeepProfile`] is ([`crate::grants::Power::KeepProfile`]).
    KeptProfiles,
    /// The desktop on this link hands the runner a sign-in's redirect (1.59, #4044): `target` is
    /// the request the person's browser made of the desktop's loopback, which the runner's host
    /// makes of a login waiting on its own, at that login's own port and path alone. Answered
    /// [`Answer::Done`] where the login took it; nothing of the login's answer crosses the link.
    /// Only a runner's host, on the link between hosts from the desktop it is paired with, carries
    /// it out; every other host refuses it [`NOT_ALLOWED`]
    /// ([`crate::grants::Power::SignInRedirect`]).
    SignInRedirect { target: RedirectTarget },
    /// **Start the runner's own sign-in of the desktop's profile** (1.79): the runner runs its own
    /// `purlis profile sign-in` of it, with pipes, as `kubectl exec -i` into its pod ran it before,
    /// and holds it to this link. Answered [`Answer::SignInStarted`] with its number on this link;
    /// what it prints is read with [`Command::SignInNext`], what is typed reaches it with
    /// [`Command::SignInInput`], and [`Command::EndSignIn`] or the link's end ends it. Refused
    /// [`NOT_STARTED`] for a profile the runner does not keep for the desktop on this link. Only a
    /// runner's host, on the link between hosts from the desktop it is paired with, runs it; every
    /// other host refuses it [`NOT_ALLOWED`] ([`crate::grants::Power::SignInRedirect`]).
    StartSignIn(SignInToStart),
    /// **What sign-in `sign_in` printed since it was last asked** (1.79), waiting a little for
    /// something where it printed nothing yet: answered [`Answer::SignInPrinted`], which says it
    /// ended once all it printed was read. Refused [`NOT_STARTED`] for none of this link's.
    SignInNext { sign_in: u32 },
    /// **Bytes typed to sign-in `sign_in`** (1.79), as they are: a pasted code and its line break,
    /// or what the person types in its terminal. Answered [`Answer::Done`].
    SignInInput {
        sign_in: u32,
        #[serde(with = "base64_bytes")]
        bytes: Vec<u8>,
    },
    /// **End sign-in `sign_in`** (1.79): its input ends, and it is stopped where it goes on.
    /// Answered [`Answer::Done`], also for one that ended already.
    EndSignIn { sign_in: u32 },
    /// The person takes browser `program` over (1.14, #2014): an act in flight answers that it
    /// was interrupted, and every act is refused in words until [`Command::HandBack`]. The lease
    /// is the host's: it stays with the person whatever becomes of the link that took it, until
    /// they hand it back. Answered [`Answer::Driving`]. The window's alone
    /// ([`crate::grants::Power::Browser`]).
    TakeOver { program: String },
    /// The person hands browser `program` back (1.14): every reference dealt before it is void.
    /// Answered [`Answer::Driving`].
    HandBack { program: String },
    /// One event of the person's in a browser they drive (1.14): refused [`NOT_DRIVING`] unless
    /// they took it over, and [`INPUT_MISSED`] where the page no longer shows what the event was
    /// aimed at. Nothing is replayed: an event that does not reach the page is dropped.
    BrowserInput {
        program: String,
        input: crate::browsing::Input,
    },
    /// The person sets the size of browser `program`'s pages, in CSS pixels (1.14): refused
    /// [`NOT_DRIVING`] unless they drive it.
    SizeBrowser {
        program: String,
        width: u16,
        height: u16,
    },
    /// The person opens the real DevTools of the page browser `program` shows (1.45, #2028),
    /// their front end `width` by `height` CSS pixels: refused [`NOT_DRIVING`] unless they drive
    /// it; sent again while open, it only sizes them. They close as the browser is handed back.
    /// Watched through a view of the kind [`ViewKind::Inspector`]. Answered [`Answer::Done`].
    /// The window's alone ([`crate::grants::Power::Inspect`]).
    Inspect {
        program: String,
        width: u16,
        height: u16,
    },
    /// One event of the person's into browser `program`'s open DevTools (1.45), aimed at what a
    /// frame of them showed: refused [`NOT_DRIVING`] unless they drive it, and [`INPUT_MISSED`]
    /// where DevTools are not open or have moved on.
    InspectorInput {
        program: String,
        input: crate::browsing::Input,
    },
    /// purlis performs a login in browser `program` (1.18, #2016): it takes the browser from the
    /// agent, goes to the login's address, fills it only on that address's origin, submits,
    /// waits for the password field to go, and hands the browser back, which then reaches that
    /// origin alone. Answered [`Answer::Browsed`] with the page it left, or refused
    /// [`BROWSER_REFUSED`] in words that carry no value. The values never show in this
    /// command's `Debug`. The window's alone ([`crate::grants::Power::LogIn`]), relayed by its
    /// host to a runner's browser from 1.38 (#2050), and never one that keeps a kept login there
    /// ([`crate::grants::Power::KeptLogin`]).
    LogIn {
        program: String,
        /// Boxed: a login is far larger than the rest of a command (1.70 gave it a `form`).
        login: Box<crate::browsing::LogIn>,
    },
    /// **purlis puts a vault value into one field of browser `program`** (1.72, #5115), under
    /// the agent's lease: the engine fills it only where the document of the field's own frame
    /// is on the approved origin at that moment, and only a one-line field. Answered
    /// [`Answer::Browsed`] with the page as it is now, or refused [`BROWSER_REFUSED`] in words
    /// that carry no value. The value never shows in this command's `Debug`. The window's alone
    /// ([`crate::grants::Power::LogIn`]). A host before 1.72 refuses it `unknown_command`.
    FillSecret {
        program: String,
        /// Boxed, as a login is.
        fill: Box<crate::browsing::FillSecret>,
    },
    /// A relaying host's word on each link it makes to another host for one window (1.22,
    /// #2511): this link is `window`'s, by the name the relaying host gives that window on
    /// every link it makes for it. Answered [`Answer::TakenBack`] with the confinements of the
    /// chats that window started over the links before, each named to this link from then on
    /// ([`crate::grants::Power::TakeBack`]). A link names one window: another name is refused
    /// [`MALFORMED`].
    TakeBack { window: String },
    /// The window names itself on a link to its own host (1.31, #2623), as the link's first
    /// command: the name it keeps for this link across its restarts, on this machine alone.
    /// Answered [`Answer::Done`]. A relaying host names the window to the other host by a digest
    /// of it, never the name ([`Command::TakeBack`]); a host that relays nothing has nothing to
    /// do with it. The window's alone ([`crate::grants::Power::NameWindow`]), never sent on, and
    /// never shown by `Debug`.
    NameWindow { name: crate::browsing::Secret },
    /// The window asks the host that relays its link to link to the other host again now (1.92,
    /// #7134): its Try now, while that link is down, rather than once the pause between tries
    /// has passed. Answered [`Answer::Done`] at once, before the try: whether it links is said
    /// as ever, `link_back` or `link_down` again. A host that relays nothing has nothing to
    /// link. The window's alone ([`crate::grants::Power::LinkNow`]), never sent on.
    LinkNow,
    /// The window asks the desktop's host to relay this link to `runner` (1.33, #2679, ADR 0078
    /// §4): the runner this machine keeps under that name, reached through its connector and
    /// linked with the key pinned at its pairing. Sent only as a link's first command but its
    /// `name_window`, before `subscribe`; from then on the host relays every command on the link
    /// to that runner, as a relaying host does, its `name_window` first. Answered [`Answer::Done`], or refused [`NOT_ALLOWED`] on a link that
    /// has sent anything else and [`NOT_STARTED`] for a runner this machine does not keep. The
    /// window's alone ([`crate::grants::Power::RelayTo`]).
    RelayTo { runner: String },
    /// The client writes a git bundle into `repo` of a held project (1.34, #2046, ADR 0078 §7):
    /// the host opens a code stream named `transfer` ([`crate::code::Header`]), reads the bundle
    /// the client writes on it until the client shuts it, at most
    /// [`crate::code::MOST_BUNDLE_BYTES`], and takes into the repository exactly the refs
    /// `refs` names, each at the commit it names: from the bundle, or already in the repository
    /// where the bundle is empty of it. A branch (`refs/heads/…`) or a snapshot of a branch's
    /// uncommitted work (`refs/purlis/snapshots/…`), and nothing else. `repo` is the
    /// repository's folder in the project, relative to it: empty for the project's own, or
    /// `workspaces/<workspace>/<repo>`. Answered [`Answer::Code`] with every branch and
    /// snapshot the repository holds after it; refused [`NOT_ALLOWED`] for a ref or a folder
    /// that is not one of those, or a bundle that carries a ref it did not name, and
    /// [`TOO_LARGE`] past the bound. The window's alone ([`crate::grants::Power::Code`]),
    /// relayed for it.
    ///
    /// `checkout`, where it names a branch among `refs`, has a repository with nothing checked
    /// out yet (one the host has just made) check its own work tree out on that branch, with the
    /// branch's snapshot's uncommitted work in it where `refs` carries one: what the runner's
    /// chats then work in. A repository with something checked out is left as it is, and a
    /// branch one of its work trees has checked out is the runner's own and is never moved.
    ///
    /// `moving` (1.44, #2048) moves a chat's work tree with the chat: `refs` are exactly the
    /// branch `checkout` names and its snapshot, and the repository's work tree is taken over
    /// onto them, checked out or not, where it is still what the two ends last agreed (it was
    /// left as a move left it, or has nothing uncommitted and no commit `checkout` lacks).
    /// Refused [`NOT_ALLOWED`] otherwise, with nothing of the repository changed. A host before
    /// 1.44 does not read it, so the window moves no chat to one.
    TakeCode {
        project: String,
        #[serde(default)]
        repo: String,
        transfer: u64,
        refs: Vec<CodeRef>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        checkout: Option<String>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        moving: bool,
        /// What the client gives this send (1.65, spec #4275): none is a host's own bound.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        held: Option<CodeHeld>,
        /// **The client waits on [`BUSY`] itself** (1.110, #9352): where another send holds the
        /// repository it is refused at once rather than queued for its turn.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        waits: bool,
        /// **The commits the bundle carries without their parents** (1.118, #9929): a send that
        /// stands on nothing the host holds is the tips alone, and the host records these in the
        /// repository's `shallow` file before it takes the bundle. At most
        /// [`crate::session::MOST_SHALLOW`]. A host before 1.118 does not read it, so a window
        /// sends one the history whole ([`CUTS_SHALLOW`]).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        shallow: Vec<String>,
    },
    /// The host writes a git bundle of `repo`'s branches back to the client (1.34, #2046): on a
    /// code stream named `transfer`, leaving out every commit `have` reaches, and shuts it once
    /// written, an empty stream where there is nothing the client lacks. Answered
    /// [`Answer::Code`] with the branches the bundle is of. The window's alone
    /// ([`crate::grants::Power::Code`]), relayed for it.
    ///
    /// `with_work` (1.44, #2048) also carries the repository's work tree as a chat moving off the
    /// host leaves it: a snapshot of its uncommitted work on the branch it is on, as
    /// `refs/purlis/snapshots/<branch>`, which the two ends agree on from then on.
    GiveCode {
        project: String,
        #[serde(default)]
        repo: String,
        transfer: u64,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        have: Vec<String>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        with_work: bool,
        /// Name and bundle the repository's turns too (1.78, #5427): every
        /// `refs/purlis/turns/<chat>/<n>/<side>` it holds, answered among `heads`. A host before
        /// 1.78 ignores it, and names none.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        with_turns: bool,
    },
    /// The client writes a chat's conversation into the host's harness folder (1.44, #2048), as
    /// the chat moves there: on a code stream named `transfer`, as `take_code` reads a bundle,
    /// at most [`crate::code::MOST_BUNDLE_BYTES`]. `conversation` is the harness's session id,
    /// and `file` where the harness's declaration keeps it, every `*` part as found and
    /// `{cwd_key}` as written: the host holds it to its own declaration of the harness that
    /// `profile` runs, and keeps it in that profile's folder there, `{cwd_key}` made from
    /// `workspace`'s folder in the held project. Answered [`Answer::Done`]; refused
    /// [`NOT_ALLOWED`] for a file that is not where the declaration keeps one. The window's
    /// alone ([`crate::grants::Power::Code`]), relayed for it.
    TakeConversation {
        project: String,
        transfer: u64,
        workspace: String,
        profile: String,
        conversation: String,
        file: String,
    },
    /// The host writes a chat's conversation back to the client (1.44, #2048), as the chat
    /// moves off it: found in the harness folder of `profile` there, as its declaration keeps
    /// it, on a code stream named `transfer`. Answered [`Answer::Conversation`] with where the
    /// declaration keeps it, as `take_conversation` names it. The window's alone
    /// ([`crate::grants::Power::Code`]), relayed for it.
    GiveConversation {
        project: String,
        transfer: u64,
        workspace: String,
        profile: String,
        conversation: String,
    },
    /// **The clones the host holds in `workspace`** of `project` (1.51, #3811): answered
    /// [`Answer::Clones`] with the folder name of each repository in the workspace's folder of
    /// the project it keeps there, none reached through a link. The window's alone
    /// ([`crate::grants::Power::Code`]), relayed for it.
    ClonesOf { project: String, workspace: String },
    /// **Every repository in the projects the host keeps** (1.69, #4569): answered
    /// [`Answer::ReposHeld`]. The window's alone ([`crate::grants::Power::Code`]), relayed for it.
    ReposHeld,
    /// **How full the host's disk is, and what holds it** (1.142, #10756): answered
    /// [`Answer::DiskHeld`] at once, with what is known now. `measure` has the host measure what
    /// holds it, where it did not lately, for a later ask to be told; without it nothing is walked,
    /// so what only asks how much is free costs nothing. The window's alone
    /// ([`crate::grants::Power::Code`]), relayed for it.
    DiskHeld {
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        measure: bool,
    },
    /// **The branches and snapshots the host holds of repository `repo` of `project`** (1.100,
    /// #7866): answered [`Answer::Code`], with what a [`Command::TakeCode`] there would answer
    /// after it, and none where the host holds no such repository yet. Only of a project the host
    /// keeps itself. The window's alone ([`crate::grants::Power::Code`]), relayed for it.
    HeadsHeld {
        project: String,
        #[serde(default)]
        repo: String,
        /// As [`Command::TakeCode`]'s `waits` (1.110, #9352).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        waits: bool,
    },
    /// **The window has fetched the work of a branch folder of `project`** (1.141, #10328): the
    /// host removes that folder, and its branch, where nothing in it would be lost with it, as it
    /// reads it then on its own disk. Answered [`Answer::FolderLetGo`]. Only of a project the host
    /// keeps itself. The window's alone ([`crate::grants::Power::Code`]), relayed for it.
    LetFolderGo {
        project: String,
        fetched: FetchedFolder,
    },
    /// **Fetch proven commits from a forge into the runner's quarantine, then into a clone**
    /// (1.113, #9362, D6 of #9337): `address` is the confirmed forge repository's (https, a host
    /// name, no user in it), each of `wants` a commit the window proved it holds whole, named by
    /// the role it plays. The host fetches each want by its exact commit into the one bare
    /// repository it keeps for that forge repository under its code store, which no chat
    /// reaches, from the ones of `bases` the clone holds; then hands the clone at `repo` of
    /// `project` only the ancestry of the wants it holds, as `refs/purlis/forge/<role>`. Ended
    /// past `most_bytes` ([`OVER_SIZE`]), past `within_secs` ([`OUT_OF_TIME`]), and by a
    /// [`Command::CodeDrop`] naming `send_id`. Answered [`Answer::ForgeFetched`], with the wants
    /// the clone holds after it: one the forge does not serve costs only itself. Held in the
    /// repository's order with every take of it ([`BUSY`] to one that `waits`). The window's
    /// alone ([`crate::grants::Power::Code`]), relayed for it.
    FetchForge {
        project: String,
        #[serde(default)]
        repo: String,
        address: String,
        wants: Vec<ForgeWant>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        bases: Vec<String>,
        most_bytes: u64,
        within_secs: u64,
        send_id: u64,
        /// As [`Command::TakeCode`]'s `waits`.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        waits: bool,
    },
    /// **How much the host holds of a send that was cut off** (1.114, #9353): ends any stream
    /// still bringing that send, then answers [`Answer::Resume`], with none held for an id it
    /// does not keep. Refused [`BUSY`] while a send holds that repository, its take included.
    /// The window's alone ([`crate::grants::Power::Code`]), relayed for it, and answered by a
    /// host only to another host's link.
    CodeResume { send_id: SendId },
    /// **Let go of the send `send_id`**, ending what is still coming of it (1.113, #9362, D10.7
    /// of #9337; 1.114, #9353): a forge fetch running under it is ended and refused, what it was
    /// bringing removed, and what the host holds of a cut-off send of it is removed: a Cancel's,
    /// or a send the window will not resume. Answered [`Answer::Done`], also for an id nothing
    /// runs or is kept under. As [`Command::CodeResume`] for who may ask.
    CodeDrop { send_id: SendId },
    /// **Undo a turn of a chat this host runs** (1.78, #5427; ADR 0081 as amended 2026-11-05):
    /// every file turn `number` of chat `chat` changed in `workspace`'s clone `repo` (its branch
    /// folder `piece`, where one is named) of `project` is put back as the turn's start had it,
    /// and the turn is marked undone, under the host's own idle check. Answered
    /// [`Answer::TurnUndone`]; [`Answer::UndoWaits`] with nothing written while a chat working
    /// there is not idle, or still recording its last turn; refused [`NOT_ALLOWED`] for a turn
    /// that is not the latest not yet undone, or one whose files changed since it ended, naming
    /// the file. The window's alone ([`crate::grants::Power::Code`]), relayed for it.
    UndoTurn {
        project: String,
        workspace: String,
        repo: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        piece: Option<String>,
        chat: String,
        number: u32,
    },
    /// **Read a file a chat on this host printed, for the window** (1.93, #6387): `path` as the
    /// chat printed it, data and never a shell line, from chat `program`'s own folder where it
    /// is relative, with every link followed on this host's side. With `reach` of
    /// [`FileReach::Workspace`], a file whose resolved path is outside the chat's workspace is
    /// answered [`FileRead::Outside`] and not read. With no `at`, only looked at; with `at`, its
    /// bytes from there, at most [`MOST_FILE_PIECE`]. Answered [`Answer::File`]; refused
    /// [`NO_SUCH_CHAT`] for a program the host does not hold. The window's alone
    /// ([`crate::grants::Power::Code`]), relayed for it.
    ReadFile {
        program: String,
        path: String,
        reach: FileReach,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<u64>,
    },
    /// The person cancels the engine's download for browser `program`'s start (1.37, #2207):
    /// the download stops, nothing of it is kept, and the start is refused in words that say
    /// so. Answered [`Answer::Done`], also where nothing is downloading for it. The window's
    /// alone ([`crate::grants::Power::Browser`]).
    CancelEngineDownload { program: String },
    /// The window's note of `program` is `note` from now on (1.39, #2025): what `programs_of`
    /// answers with the program to a window that comes back. The host keeps it and never reads
    /// it. Answered [`Answer::Done`]; refused [`TOO_LARGE`] past [`ProgramNote::MOST`] bytes, keeping
    /// the one before, and [`NO_SUCH_CHAT`] for a program the host does not hold. The window's
    /// alone ([`crate::grants::Power::Reattach`]).
    NoteProgram { program: String, note: ProgramNote },
    /// **Note what `program` has started outside its process group so far** (1.80, #5806), so
    /// it ends with the program however the program ends: the window asks as the harness's hook
    /// says it started a background shell or a monitor. Nothing for a program whose start did
    /// not ask its strays to end with it, or that has ended. Answered [`Answer::Done`] once
    /// noted; refused [`NO_SUCH_CHAT`] for a program the host does not hold. The window's
    /// alone ([`crate::grants::Power::Reattach`]).
    NoteStrays { program: String },
    /// **Hold `program` still, or let it go on** (1.85, #6015, ADR 0076 §4): with `still`, its
    /// whole process group is stopped, as Ctrl-Z stops it; without, it is continued. What left
    /// its group is not held. Nothing for a program that has ended. Answered [`Answer::Done`];
    /// refused [`NO_SUCH_CHAT`] for a program the host does not hold. The window's alone
    /// ([`crate::grants::Power::Reattach`]).
    Hold { program: String, still: bool },
    /// **End `program` as a hibernation** (1.96, #7630, ADR 0076 as amended 2026-11-25): the
    /// host records that the end is its own lowest act, stops the program and everything it
    /// started, and **drops its engine** and forgets it, so its memory is returned, which
    /// [`Command::Stop`] (keeps it until closed) does not. Its end is told as a hibernation: it
    /// writes no `run.ended`. Answered [`Answer::Done`] once it has ended; refused
    /// [`NO_SUCH_CHAT`] for a program the host does not hold. The window's alone
    /// ([`crate::grants::Power::Reattach`]).
    Hibernate { program: String },
    /// **Where the host's own event log ends now** (1.41, #3393): its device and the `seq` of
    /// its last line, 0 for none, answered [`Answer::LogEnd`]: the cursor a client that holds
    /// none of it subscribes from, so it is pushed what is written from now on. Refused
    /// [`NOT_STARTED`] by a host whose binary keeps no event log. The window's, and its host's
    /// relaying it ([`crate::grants::Power::EventLog`]).
    LogEnd,
    /// **A person at a terminal asks for a skill's grade** (1.63, SK-61, #3241): its plan, or its
    /// start on the consent of the plan they read. `terminal`'s alone. The host asks the one
    /// window that holds the project at `project_path` ([`Pushed::GradeAsked`]), and answers
    /// [`Answer::GradeAnswered`], or refuses `no_such_project` where no window holds it.
    AskGrade {
        project: String,
        project_path: String,
        ask: GradeAsk,
    },
    /// **The window's answer to [`Pushed::GradeAsked`] `question`** (1.63). Taken only from the
    /// link that was asked.
    AnswerGrade { question: u64, answer: GradeAnswer },
    /// **One step of the grade started by [`Pushed::GradeAsked`] `question`** (1.63), which the
    /// link that asked is pushed ([`Pushed::GradeStep`]). Refused where nobody follows it any
    /// more, and the window stops the grade on that: the floor under [`Pushed::StopGrade`], which
    /// a full queue can lose.
    GradeStep { question: u64, step: GradeStepTold },
    /// **Audit a skill change the person makes at their terminal** (1.82, SK-11a, #6030): one
    /// install, update or removal of skills installed from a source, in the project at
    /// `project_path`, an org's project (`[skill_policy]` in its `charter.toml`). `terminal`'s
    /// alone ([`crate::grants::Power::AuditSkillChange`]). The host writes it in the event log it
    /// holds, as the terminal's, and answers [`Answer::Done`] once it is durable, before the
    /// terminal changes anything; refused [`NOT_RECORDED`] in the binary's words where it is not
    /// written, the folder is not there or the project has no controls.
    AuditSkillChange {
        project_path: String,
        change: SkillChangeAudit,
    },
}

/// **A skill change made at a terminal, as the host audits it** (1.82, SK-11a): metadata only
/// (ADR 0075 §4). Who made it is not on the wire: the host says it, from the scope it admitted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillChangeAudit {
    pub act: SkillAct,
    /// The level, as a sentence names it (`project`, `workspace ops`).
    pub level: String,
    /// The skills' names.
    pub skills: Vec<String>,
    /// The source as an audit names it: an `https://` URL without query or fragment,
    /// `extension:<id>`, or `local:<label>`.
    pub source: String,
    /// The commit or revision installed or updated to, or, for a removal, the one it was pinned
    /// to.
    pub pin: String,
}

/// The three skill changes an org's project audits (1.82).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillAct {
    Install,
    Update,
    Remove,
}

/// **What a client gives one send of code** (1.65, spec #4275): a pool's limits as they stand,
/// so the runner's end follows them with nothing restarted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeHeld {
    pub most_bytes: u64,
    pub within_secs: u64,
    /// **The bundle's exact length** (1.103, #3070), where the client sends one: a host of 1.103
    /// or later takes nothing from a stream that ends short of it, which a send given up on
    /// leaves, its stream reset (Yamux reads a reset as the end). A host before reads no such
    /// field and still relies on git's own check of the pack.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes: Option<u64>,
    /// **The client's name for this send** (1.110, #9352), the same however often it is sent
    /// again: a second sender that names a send the runner is taking is told so
    /// ([`RefusalData::send_id`]). A host before 1.110 reads no such field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub send_id: Option<SendId>,
    /// **The whole bundle's SHA-256, in lowercase hex** (1.114, #9353). With
    /// [`CodeHeld::bytes`] and [`CodeHeld::send_id`], the runner keeps what the send brought if
    /// it ends early, and takes it only once it holds that many bytes hashing to this. A host
    /// before 1.114 reads no such field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<BundleSha256>,
    /// **Where in the bundle this send's first byte is** (1.114, #9353), on a resume: how many
    /// the runner answered `code_resume` it holds. None starts from the beginning.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<u64>,
}

/// **A commit a forge fetch wants, and the role it plays** (1.113, #9362): what
/// [`Command::FetchForge`] names and [`Answer::ForgeFetched`] answers.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ForgeWant {
    pub role: ForgeRole,
    /// The commit, as forty hexadecimal digits.
    pub oid: String,
}

/// **Which of a clone's forge refs a want is** (1.113, #9362, D6 of #9337): the clone keeps it as
/// `refs/purlis/forge/<role>`, at most one of each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ForgeRole {
    /// The tip of the branch's upstream.
    Upstream,
    /// The tip of the forge's default branch.
    Default,
    /// The merge base with the upstream, where its tip was not served.
    BaseUpstream,
    /// The merge base with the default branch, where its tip was not served.
    BaseDefault,
}

impl ForgeRole {
    /// Its word, as the clone's ref names it.
    pub fn word(self) -> &'static str {
        match self {
            ForgeRole::Upstream => "upstream",
            ForgeRole::Default => "default",
            ForgeRole::BaseUpstream => "base-upstream",
            ForgeRole::BaseDefault => "base-default",
        }
    }
}

/// **How far a forge fetch has come** (1.113, #9362): [`Pushed::CodeFetchProgress`]'s phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FetchPhase {
    /// Asked, and no byte of a pack has come yet.
    Waiting,
    /// A pack is coming.
    Fetching,
    /// What came is being checked whole.
    Checking,
    /// What came is going into the clone.
    Entering,
}

/// One ref of a repository and the commit it is at (1.34): what `take_code` names and `code`
/// answers.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CodeRef {
    /// Its full name: `refs/heads/<branch>` or `refs/purlis/snapshots/<branch>`.
    pub name: String,
    /// The commit, as forty hexadecimal digits.
    pub oid: String,
}

/// **A chat an undo waits on** (1.78, #5427): [`Answer::UndoWaits`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UndoWaitsOn {
    /// Its number on the host.
    pub number: u32,
    /// What it is doing, as a sentence goes on after its name: "is running". UI text, so on the
    /// wire it is `doing`, not `state`: a `state` is a snake_case word a program reads (V76).
    #[serde(rename = "doing")]
    pub state: String,
}

/// **One repository a host holds** (1.69, #4569): what [`Answer::ReposHeld`] lists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoHeld {
    /// The project it is in, by the id the host keeps that project's folder under.
    pub project: String,
    /// Where it is in that project, `/`-separated: empty for the project's own repository.
    pub path: String,
    /// Each ref it holds, but another repository's branches as last fetched
    /// (`refs/remotes/…`) and what a desktop sent it (`refs/purlis/…`), at the commit it
    /// reaches, `HEAD` at the commit checked out, and each stash under the newest as
    /// `refs/stash@{<n>}` (#4781), which only the stash's log holds.
    pub refs: Vec<CodeRef>,
    /// Each file of its work tree that differs from what it has checked out.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changed: Vec<ChangedFile>,
}

/// **A file of a repository's work tree that no commit has** (1.69, #4569), and what it holds
/// now: `blob:<oid>` for a file's bytes as git names them with no filter run, `link:<target>`
/// for a link, `folder` for a folder, or none where the file is gone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangedFile {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub now: Option<String>,
}

/// What a [`Command::Confine`] asks for (1.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Confine {
    /// The id the window gives it, which a start's [`Launch::confinement`] names.
    pub confinement: String,
    /// The project it is for, by its stable id, which the host holds.
    pub project: String,
    /// What its proxy carries and what runs beside it.
    pub plan: ConfinePlan,
    /// Whether its proxy holds a connection to a host nothing lists while the person is asked.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub asks: bool,
    /// **The families the window's resolution of the project's policy does not enforce for this
    /// chat** (1.94, the Q308 follow-up): `"asks"`, where its board answers a host nothing
    /// lists Allow with nobody asked, and `"network"`, where its proxy carries such a host. The
    /// host tells each one so carried ([`SandboxTold::Lifted`]), and the window, which alone
    /// resolves the policy and knows the chat, logs it. None, as a host before 1.94 reads it:
    /// both enforced.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lifted: Vec<String>,
}

/// **The request a browser made of a sign-in's redirect** (1.59, #4044): it holds a one-time code,
/// so it prints as nothing in a log.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RedirectTarget(pub String);

impl std::fmt::Debug for RedirectTarget {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RedirectTarget(..)")
    }
}

/// A chat's confinement as the window planned it (1.4): its proxy's reach and ports, and what
/// runs beside it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfinePlan {
    /// Each host its sandbox lists, with the layer that lists it, in the order they decide.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub listed: Vec<Listed>,
    /// The hosts policy pins as never allowed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub never: Vec<String>,
    /// The ports of the machine withdrawn while the chat runs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub withdrawn: Vec<u16>,
    /// Every host is carried: the floor.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub anything: bool,
    /// The ports a tunnel, and a plain request, is carried to for a host listed without one.
    pub tunnel_ports: Vec<u16>,
    pub plain_ports: Vec<u16>,
    /// A host listed without a port is carried on every port.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub any_port: bool,
    /// What runs beside the proxy.
    pub beside: Beside,
    /// The services on the machine the chat was given, each by its port.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub given: Vec<u16>,
    /// The chat's forge route (one login, ADR 0128 D3a): where its proxy hands a `CONNECT` to a
    /// forge host, and the hosts it never tunnels to. Only a plan made for a chat of this machine
    /// has one, for a proxy that runs on it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forge: Option<ForgeEgress>,
}

/// A chat's forge route as its proxy is told it ([`ConfinePlan::forge`]).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForgeEgress {
    /// The forge hosts its proxy never tunnels to.
    pub denied: Vec<String>,
    /// The listener's loopback address and port.
    pub door: std::net::IpAddr,
    pub port: u16,
    /// The forge hosts handed to the listener.
    pub hosts: Vec<String>,
    /// The run's hand-off secret, in hex: what its proxy proves to the door and the door proves
    /// back. Empty in a plan that has none, which is refused.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub handoff: String,
}

// Written by hand so the secret is in no Debug line.
impl std::fmt::Debug for ForgeEgress {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ForgeEgress")
            .field("denied", &self.denied)
            .field("door", &self.door)
            .field("port", &self.port)
            .field("hosts", &self.hosts)
            .field("handoff", &"..")
            .finish()
    }
}

/// A host a confinement's proxy carries, and the layer that lists it (1.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listed {
    pub host: String,
    pub layer: Layer,
}

/// The layer that lists a host (1.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layer {
    Open,
    Persona,
    You,
    Chat,
    Project,
}

/// What runs beside a confinement's proxy (1.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Beside {
    /// A temp folder of the chat's own, with its ssh route.
    Wrapped,
    /// Nothing but its ssh route, in a folder of its own inside `routes`.
    ProxyOnly { routes: String },
}

/// The window's change to a confinement's reach (1.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "change", rename_all = "snake_case")]
pub enum ReachChange {
    /// The person allowed `host` at `layer`.
    Allow { host: String, layer: Layer },
    /// An Allow of `host` at `layer` was removed.
    Forget { host: String, layer: Layer },
    /// The person kept `host` blocked.
    KeepBlocked { host: String },
    /// `port` of the machine is carried no longer.
    WithdrawPort { port: u16 },
    /// Whether a connection held past its hold waits on (1.84, #6007): `true` while the person
    /// is Quiet, and `false` as Quiet ends, when one past its hold times out at once (ADR 0121
    /// decision 13). Taken by a confinement whose proxy asks nobody as a change of nothing.
    HoldAsksOpen { open: bool },
    /// The chat moved on from what is held on `target`, a host and port (1.87, R-290): it ends
    /// now as a timeout does. Taken by a confinement whose proxy asks nobody as a change of
    /// nothing.
    GiveUp { target: String },
    /// The person allowed `host` for the chat's next attempt at it alone, from its block, with
    /// no ask open (1.88, T1-34, R-291): that attempt goes on and uses it up.
    AllowNext { host: String },
    /// An Allow next time of `host` was removed before it was used (1.88, T1-34).
    ForgetNext { host: String },
}

/// Where a confinement is, as the host started it (1.4): its proxy's ports on the loopback
/// interface, and the folders beside it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Confined {
    pub confinement: String,
    pub http: u16,
    pub socks: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tmp: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub routed: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ssh: Option<String>,
    /// The services of the host's machine, by port, that the plan gave the chat for it alone and
    /// the host started it without, since the host's own sandbox for the project does not give
    /// them (1.23, #2510).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<u16>,
    /// The name of the machine the host runs on, as its system names it, where it left a
    /// service out (1.23, #2510): what the window names the runner by when it asks about one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_name: Option<String>,
}

/// What a confinement's board of live asks holds now (1.4).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReachNow {
    /// The hosts and ports the person is being asked about.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub asked: Vec<String>,
    /// The hosts allowed live, each with its layer.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_live: Vec<Listed>,
    /// The hosts allowed for the chat's next attempt and not used yet (1.88, T1-34).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub next: Vec<String>,
}

/// What a confinement's proxy did, as the host tells the window (1.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "told", rename_all = "snake_case")]
pub enum SandboxTold {
    /// It refused `host` on `port`, which nothing lists.
    Refused { host: String, port: u16 },
    /// It refused `host` on `port` as an address of the machine, or a link-local one; or, where
    /// `host` is the sentence that says so, because the machine's addresses could not be read.
    RefusedLocal { host: String, port: u16 },
    /// It has refused `count` hosts past the ones it names.
    RefusedMore { count: u64 },
    /// It carried `times` connections to `target` (none for the hosts past those it tells
    /// apart), let through by `by`: the decision's word.
    Reached {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        target: Option<String>,
        by: String,
        times: u64,
    },
    /// Ask the person about `targets`, each a host and port: one ask.
    Asked { targets: Vec<String> },
    /// A connection to `target` was held and nobody answered.
    TimedOut { target: String },
    /// The chat's next attempt at `target` used up its Allow next time · once (1.88, T1-34,
    /// Q278), so the window audits its end.
    UsedNext { target: String },
    /// An Allow next time · once of `target` ended without its attempt (1.88, T1-34, Q278):
    /// put out past the most a board keeps, or by a Keep blocked. The window audits its end.
    DroppedNext { target: String },
    /// It let `target`, a host and port, through only because `family` (one of
    /// [`Confine::lifted`]) is not enforced for the chat (1.94): the window writes the line of
    /// the chat's enforcement log where the family logs. Told only where the window named it.
    Lifted { family: String, target: String },
}

/// What a [`Command::Start`] asks for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Start {
    /// The project the chat is in, by its stable id: the ULID in its `charter.toml`
    /// (`[project].id`, V76). Never a path, which differs from machine to machine.
    pub project: String,
    /// Its workspace, or the project's root.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<String>,
    /// Its harness, or the project's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub harness: Option<String>,
}

/// **A desktop's profile, as its runner keeps it** (1.43, #2049): what [`Command::KeepProfile`]
/// sends, and nothing else. No sign-in or vault reference of the desktop's profile has a field
/// here, so none can reach a runner through it; its settings files do, since 1.50 (#3448).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileToKeep {
    /// The name the desktop's chats run on it by.
    pub name: String,
    /// Its harness, as a profile's kind names it: `claude`, `codex` or `opencode`.
    pub harness: String,
    /// Only a sandboxed chat starts on it (#2037).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sandbox_only: bool,
    /// The harness version the desktop's profile is pinned to (#2038), where it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pinned: Option<String>,
    /// The profile's settings files (1.50, #3448), which the runner keeps in place of the ones
    /// it kept before: none left out is kept there. Left out, it leaves them as they are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<Vec<SettingsFile>>,
    /// How many settings files this link staged for it (1.56, #4081,
    /// [`Command::StageProfileSettings`]), which the runner keeps as [`Self::settings`] says of
    /// files sent here. It refuses a count that is not what it holds, and both fields at once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings_staged: Option<u32>,
    /// That what was staged is only what changed (1.61, #4088): the runner keeps what it holds,
    /// with those files in place and these removed, or refuses.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings_changed: Option<ChangedSettings>,
}

/// **What a [`ProfileToKeep`] says of the settings it did not send** (1.61, #4088).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangedSettings {
    /// The paths the desktop no longer has.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub removed: Vec<String>,
    /// [`whole_settings_digest`] of all the settings as the desktop has them. A runner keeps
    /// nothing whose result is not this, so what it listed cannot decide what it keeps.
    pub whole: String,
}

/// **A settings file a runner holds** (1.61, #4088): its path, and [`settings_digest`] of its
/// bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeldSetting {
    pub path: String,
    pub digest: String,
}

/// **The digest of a settings file's bytes** (1.61, #4088): SHA-256, in lower-case hex.
pub fn settings_digest(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    crate::auth::hex(&sha2::Sha256::digest(bytes))
}

/// Whether `digest` is one [`settings_digest`] could have written.
pub fn is_settings_digest(digest: &str) -> bool {
    digest.len() == 64
        && digest
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// **The digest of a profile's settings together** (1.61, #4088): each path, its length first so
/// that no two sets read alike, and its file's digest, in the order of the paths.
pub fn whole_settings_digest<'a>(files: impl IntoIterator<Item = (&'a str, &'a str)>) -> String {
    use sha2::Digest as _;
    let sorted: BTreeMap<&str, &str> = files.into_iter().collect();
    let mut whole = sha2::Sha256::new();
    whole.update(b"purlis profile settings 1\0");
    for (path, digest) in sorted {
        whole.update((path.len() as u64).to_le_bytes());
        whole.update(path.as_bytes());
        whole.update(digest.as_bytes());
    }
    crate::auth::hex(&whole.finalize())
}

/// **The page of `held` an [`Answer::SettingsHeld`] carries**, within a control frame: those
/// after `after` in the order of their paths, and whether more follow.
pub fn settings_held_page(
    mut held: Vec<HeldSetting>,
    after: Option<&str>,
) -> (Vec<HeldSetting>, bool) {
    held.sort_by(|a, b| a.path.cmp(&b.path));
    let mut size = 0;
    let mut page = Vec::new();
    for one in held {
        if after.is_some_and(|after| one.path.as_str() <= after) {
            continue;
        }
        size += PIECE_FRAMING
            + one.digest.len()
            + serde_json::to_string(&one.path).map_or(0, |p| p.len());
        if size > MOST_BATCH_BYTES && !page.is_empty() {
            return (page, true);
        }
        page.push(one);
    }
    (page, false)
}

/// **One settings file of a profile** (1.50, #3448): its path under the harness's settings
/// folder, `/`-separated (`settings.json`, `agents/review.md`), and its bytes.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsFile {
    pub path: String,
    #[serde(with = "base64_bytes")]
    pub bytes: Vec<u8>,
}

/// A settings file may carry a secret (an MCP server's environment), so its bytes are never
/// written to a log through `Debug`.
impl std::fmt::Debug for SettingsFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SettingsFile")
            .field("path", &self.path)
            .field("bytes", &self.bytes.len())
            .finish()
    }
}

/// **The most bytes of settings files a runner holds for one profile** (#4081, D-4081-1): more
/// than twice the largest real profile measured (58 MiB of skills), and what a link holds in
/// memory until they are kept.
pub const MOST_PROFILE_SETTINGS_BYTES: usize = 128 * 1024 * 1024;

/// **The most settings files a runner holds for one profile** (#4081, D-4081-2).
pub const MOST_PROFILE_SETTINGS_FILES: usize = 8192;

/// **The most bytes of settings a runner of 1.64 or later stages from its desktop on one link**
/// (spec #4275): the most a pool's limit can be, 1 GiB, and room for a file rewritten without its
/// credentials to come out longer. The pool's limit itself is the desktop's, and only the paired
/// desktop stages settings. What a runner tells its desktop it holds stays within
/// [`MOST_PROFILE_SETTINGS_BYTES`] and [`MOST_PROFILE_SETTINGS_FILES`].
pub const MOST_PROFILE_SETTINGS_STAGED_BYTES: usize = 1032 * 1024 * 1024;

/// **The most settings files a runner of 1.64 or later stages on one link** (spec #4275).
pub const MOST_PROFILE_SETTINGS_STAGED_FILES: usize = 65_536;

/// The longest path of a settings file a runner holds, the most a path names on Linux.
const MOST_SETTINGS_PATH_BYTES: usize = 4096;

/// The most a [`SettingsBatch`]'s pieces take on the wire, leaving a control frame room for the
/// rest of the call and the profile's name.
const MOST_BATCH_BYTES: usize = crate::link::MOST_CONTROL_FRAME_BYTES / 4 * 3;

/// What frames one [`SettingsPiece`] on the wire beside its path and bytes.
const PIECE_FRAMING: usize = 48;

/// **Part of a profile's settings, staged on a link** (1.56, #4081): what
/// [`Command::StageProfileSettings`] sends, each within a control frame.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsBatch {
    /// The profile they are of, by the name [`ProfileToKeep`] then names.
    pub profile: String,
    pub pieces: Vec<SettingsPiece>,
}

/// **A settings file, or a piece of a large one** (1.56, #4081): its pieces follow one another,
/// the first with no `continues`.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsPiece {
    pub path: String,
    /// More of the file the piece before this one began.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub continues: bool,
    #[serde(with = "base64_bytes")]
    pub bytes: Vec<u8>,
}

/// As [`SettingsFile`]'s: its bytes are never written to a log through `Debug`.
impl std::fmt::Debug for SettingsPiece {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SettingsPiece")
            .field("path", &self.path)
            .field("continues", &self.continues)
            .field("bytes", &self.bytes.len())
            .finish()
    }
}

/// **`files`, the settings of `profile`, as the batches that carry them** (1.56, #4081), in
/// order, each one's pieces within a control frame, however large one file is.
pub fn settings_in_batches(profile: &str, files: Vec<SettingsFile>) -> Vec<SettingsBatch> {
    let mut batches = Vec::new();
    let mut pieces = Vec::new();
    let mut size = 0;
    for file in files {
        let framing = PIECE_FRAMING + serde_json::to_string(&file.path).map_or(0, |p| p.len());
        let mut rest = file.bytes.as_slice();
        let mut continues = false;
        loop {
            // Room for at least one byte, or the batch goes as it is.
            if !pieces.is_empty() && size + framing + 4 > MOST_BATCH_BYTES {
                batches.push(SettingsBatch {
                    profile: profile.to_owned(),
                    pieces: std::mem::take(&mut pieces),
                });
                size = 0;
            }
            // Their bytes cross as base64: 3 bytes in each 4.
            let room = (MOST_BATCH_BYTES.saturating_sub(size + framing) / 4 * 3).max(3);
            let (now, later) = rest.split_at(rest.len().min(room));
            size += framing + now.len().div_ceil(3) * 4;
            pieces.push(SettingsPiece {
                path: file.path.clone(),
                continues,
                bytes: now.to_vec(),
            });
            rest = later;
            continues = true;
            if rest.is_empty() {
                break;
            }
        }
    }
    if !pieces.is_empty() {
        batches.push(SettingsBatch {
            profile: profile.to_owned(),
            pieces,
        });
    }
    batches
}

/// **The settings a link has staged for one profile** (1.56, #4081): whole files, held in memory
/// and only here, so a link that ends, or a batch refused, leaves nothing of them. Held to
/// [`MOST_PROFILE_SETTINGS_STAGED_BYTES`] and [`MOST_PROFILE_SETTINGS_STAGED_FILES`] as they arrive. It judges
/// the shape of what arrives and nothing of what it says: a runner checks the whole files as it
/// checks files one `keep_profile` carries, once they are all here.
#[derive(Debug, Default)]
pub struct StagedSettings {
    profile: Option<String>,
    files: Vec<SettingsFile>,
    paths: std::collections::HashSet<String>,
    bytes: usize,
}

impl StagedSettings {
    /// Takes `batch` in, or says why it is refused: for another profile than the batches before
    /// it, a file twice, a piece of no file begun, or over a limit.
    pub fn add(&mut self, batch: SettingsBatch) -> Result<(), String> {
        let SettingsBatch { profile, pieces } = batch;
        if self.profile.get_or_insert_with(|| profile.clone()) != &profile {
            return Err("these settings are of another profile than the ones before".to_owned());
        }
        for piece in pieces {
            self.bytes += piece.bytes.len();
            if self.bytes > MOST_PROFILE_SETTINGS_STAGED_BYTES {
                return Err(format!(
                    "these settings are over the {} MiB a runner holds for a profile",
                    MOST_PROFILE_SETTINGS_STAGED_BYTES / (1024 * 1024)
                ));
            }
            if piece.path.len() > MOST_SETTINGS_PATH_BYTES {
                return Err("a settings file's path is longer than a path can be".to_owned());
            }
            if piece.continues {
                match self.files.last_mut() {
                    Some(file) if file.path == piece.path => file.bytes.extend(piece.bytes),
                    _ => return Err("a piece of a settings file came with no start".to_owned()),
                }
                continue;
            }
            if self.files.len() >= MOST_PROFILE_SETTINGS_STAGED_FILES {
                return Err(format!(
                    "these settings are over the {MOST_PROFILE_SETTINGS_STAGED_FILES} files a runner \
                     holds for a profile"
                ));
            }
            if !self.paths.insert(piece.path.clone()) {
                return Err("a settings file came twice".to_owned());
            }
            self.whole_so_far();
            self.files.push(SettingsFile {
                path: piece.path,
                bytes: piece.bytes,
            });
        }
        Ok(())
    }

    /// The files staged, as `profile`'s, where they are the `files` its `keep_profile` counts.
    pub fn finished(mut self, profile: &str, files: u32) -> Result<Vec<SettingsFile>, String> {
        let same = self.profile.as_deref().is_none_or(|p| p == profile);
        if !same || self.files.len() != files as usize {
            return Err("the settings staged are not the ones this keep names".to_owned());
        }
        self.whole_so_far();
        Ok(self.files)
    }

    /// The last file staged, whole now, holding no more memory than its bytes (#4396): its pieces
    /// grew it as they came, and a profile near its limit is held in memory once.
    fn whole_so_far(&mut self) {
        if let Some(file) = self.files.last_mut() {
            file.bytes.shrink_to_fit();
        }
    }
}

/// **Whether a profile a runner keeps is signed in there**, as its harness says (1.43, #2049).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileStanding {
    /// The harness says it is signed in.
    SignedIn,
    /// The harness says it is not: a chat on it does not start there until it is.
    SignedOut,
    /// The runner is fetching the harness version the profile pins, so its harness cannot say
    /// yet (1.53, #4008): asked again once the fetch has ended, it answers.
    Fetching,
    /// The harness did not say, or has no way to; and a word a later minor adds.
    #[serde(other)]
    CannotTell,
}

/// **The branch folder a chat stands in** (1.111, #9608), as a window names it to the runner it
/// starts that chat on: the repo and folder name under `.worktrees/`, the branch checked out in
/// it, and what a commit and the forge need there. No path: each end has its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BranchFolder {
    pub repo: String,
    pub piece: String,
    pub branch: String,
    /// The person's commit name and email, as their own commits in that clone would use.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    /// The clone's `origin`, where it is an https address with nothing but a host and a path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
    /// The branch its branch was cut from, as the clone records it (`origin/main`; 1.125,
    /// #10313).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
}

/// **A branch folder whose work a window has fetched** (1.141, #10328), as [`Command::LetFolderGo`]
/// names it. No path: the host finds it among its own branch folders, by names alone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FetchedFolder {
    pub workspace: String,
    pub repo: String,
    /// The folder's name. Absent, the folder its branch is checked out in: what a start asks,
    /// which knows the branch and not who had it before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// A folder that is not to go: the one the chat about to start will stand in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub but: Option<String>,
    pub branch: String,
    /// The commit the window holds of `branch`, by its whole name: the folder goes only where its
    /// branch is at exactly this one.
    pub commit: String,
}

/// **What became of a folder whose work was fetched** ([`Command::LetFolderGo`], 1.141).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FolderCameTo {
    /// It is gone from the host, and its branch with it.
    Gone { folder: String },
    /// The host has no such folder.
    NotThere {},
    /// It stays as it is, and why, as a clause: "it holds uncommitted changes (`a.md`)". It names
    /// files at most, and never what is in one.
    Kept { folder: String, why: String },
}

/// What a [`Command::StartProgram`] asks for: the full start (1.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartProgram {
    /// The project it is in, by its stable id ([`Start::project`]).
    pub project: String,
    /// What kind of hosted program it is.
    pub kind: ProgramKind,
    /// Its workspace, or the project's root.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<String>,
    /// For a [`ProgramKind::Harness`], which harness, or the project's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub harness: Option<String>,
    /// The id the program is to have: its chat's own (ADR 0066), so a client that knows its
    /// chats finds each again. A host mints one where none is given (1.2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub program: Option<String>,
    /// The run this start begins (ADR 0066), where the client minted one (1.2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    /// The chat's number in its project: what its hooks carry and its per-chat files are named
    /// by. A host deals the next where none is given, and never one a program it holds in the
    /// project already has (1.2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<u32>,
    /// The persona it runs as, or the project's default (1.2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub persona: Option<String>,
    /// The digest of what the person allowed of that persona on the desktop that starts it on a
    /// runner (1.55, #4071): the runner arms the persona's tools only where this is the digest
    /// of the persona as it reads it. None where nothing is allowed there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools_allowed: Option<String>,
    /// The digest of each tool line of that persona the person allowed on the desktop that
    /// starts it on a runner (1.122, #10140): the runner arms each tool whose line, as it reads
    /// the persona, has a digest named here, and no other. None where no line is allowed there,
    /// and from a desktop before 1.122.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools_allowed_lines: Option<Vec<String>>,
    /// Whether the plane's skills reach it, as the desktop that starts it on a runner read the
    /// Skill studio's flag (1.62, SK-20b #3084): the runner arms it with the project's skills by
    /// this word, not its own machine's. None where the starter does not say, and the host reads
    /// its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plane_skills: Option<bool>,
    /// The profile it runs on, or none (1.2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// The digest of the settings that profile was last kept with on the runner that starts it,
    /// their contents ([`whole_settings_digest`]) with their modes (1.99, #7863): the runner
    /// starts it only where what it holds of the profile, read off its disk then, comes to this,
    /// and refuses [`PROFILE_CHANGED`] otherwise. None where the desktop kept the profile for
    /// this start, and the runner holds it to nothing more.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_held: Option<String>,
    /// The size its terminal starts at, in columns and rows (1.2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cols: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows: Option<u16>,
    /// The harness's conversation to carry on, by its own id (1.2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resume: Option<String>,
    /// What is typed to the harness once it is ready (1.2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_message: Option<String>,
    /// The person chose to run this one without the sandbox (ADR 0067 §7, 1.2): taken from a
    /// `local-ui` link alone ([`crate::grants::Power::OptOut`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub without_sandbox: bool,
    /// The window's own start, composed above its seam: given only by the window, on a
    /// `local-ui` link, or by its host relaying it over the link between hosts
    /// ([`crate::grants::Power::Launch`]) (1.2). A start with none is composed by the host from
    /// what the rest of it names.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launch: Option<Launch>,
    /// For a [`ProgramKind::Browser`], what it may reach (1.11): absent, nothing listed and
    /// every site new to the project refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reach: Option<crate::browsing::BrowserReach>,
    /// For a start the host composes (no `launch`), the id the confinement it starts the
    /// program in is to have (1.16): that confinement is named to the link the start came on,
    /// its proxy asks that link about each host nothing lists, and the answer says where it is
    /// ([`Answer::ProgramStarted`]'s `confined`). Taken from a link that may confine alone
    /// ([`crate::grants::Power::Confine`]). Absent, the host names it to no link and its proxy
    /// asks nobody.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confinement: Option<String>,
    /// For a start that names its `confinement`, the services of the host's machine, by port,
    /// the person allowed this chat for it alone where the chat was planned (1.26, #2590): the
    /// host leaves out of the confinement it composes each one its own sandbox does not give,
    /// names them in that confinement's `left_out` ([`Confined::left_out`]), and its proxy asks
    /// the link it is named to about each. Taken from a link that may confine alone
    /// ([`crate::grants::Power::Confine`]), and only beside a `confinement`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alone: Vec<u16>,
    /// For a [`ProgramKind::Browser`], the kept login it opens from (1.27, #2021): it starts
    /// signed in from that login's store, held to the login's site from its first moment. The
    /// window's alone, on its own device ([`crate::grants::Power::KeptLogin`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept: Option<crate::browsing::KeptLogin>,
    /// What the window keeps of the program in its host (1.39, #2025): its own words, which the
    /// host never reads and answers back with the program to `programs_of`, at most
    /// [`ProgramNote::MOST`] bytes. Taken from a link that may take programs back alone
    /// ([`crate::grants::Power::Reattach`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<ProgramNote>,
    /// The program ends with its window (1.42, #3274): once the host's last window link ends
    /// without a `quit`, the host ends it at once, rather than keeping it for the grace period a
    /// window has to come back in. Taken from a `local-ui` link alone; a browser never takes it.
    /// A grade's chat is started so (SK-16).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ends_with_its_window: bool,
    /// For a [`ProgramKind::Browser`], how its views over a link between hosts are held (1.49,
    /// #3297): its pool's own settings, given by the window as it starts the browser on the
    /// pool's runner. Absent, they are held to [`crate::browsing::LinkFrames::DEFAULT`]. A start
    /// whose `link_frames` are out of bounds is refused `malformed`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_frames: Option<crate::browsing::LinkFrames>,
    /// The id of the Start the person pressed (1.98, #7864): the window makes one as the start
    /// begins and names it on each step of it in its own diagnostic log, and the host names it on
    /// its `harness_spawn` line, so the two logs' lines join up. A ULID's shape alone
    /// ([`crate::steps::StartId::parse`]): a host writes one of any other shape nowhere. A host
    /// before 1.98 ignores it, as it ignores any field it does not know, and a start without one
    /// starts as before. Never read to decide anything.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
    /// **A chat started on a runner: its forge route on the desktop** (1.107, #8734), which the
    /// runner serves its chat's forge connections through, on forge streams of the link. A host
    /// that composes the chat makes its own doors for it and wires the chat to them. Absent, the
    /// chat is started as before 1.107. A host before 1.107 ignores it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forge: Option<crate::forge::Forwarded>,
    /// **For a [`ProgramKind::Probe`], the clone its dry-run push runs in** (1.108, #8288): a
    /// folder relative to the start's workspace, never above it. A Probe start must name one,
    /// and a start of any other kind that names one is refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub probe_clone: Option<String>,
    /// For a start a pool's runner composes, the branch folder the chat stands in (1.111,
    /// #9608). Absent, it starts in its workspace's folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch_folder: Option<BranchFolder>,
}

impl StartProgram {
    /// A start of `kind` in `project`, with nothing else said.
    pub fn of(project: impl Into<String>, kind: ProgramKind) -> StartProgram {
        StartProgram {
            project: project.into(),
            kind,
            workspace: None,
            harness: None,
            program: None,
            run: None,
            number: None,
            persona: None,
            profile: None,
            profile_held: None,
            cols: None,
            rows: None,
            resume: None,
            first_message: None,
            without_sandbox: false,
            tools_allowed: None,
            tools_allowed_lines: None,
            plane_skills: None,
            launch: None,
            reach: None,
            confinement: None,
            alone: Vec::new(),
            kept: None,
            note: None,
            ends_with_its_window: false,
            link_frames: None,
            start: None,
            forge: None,
            probe_clone: None,
            branch_folder: None,
        }
    }
}

/// What the window composed for a start above its seam: the program and its words, and what
/// its environment is made of (1.2). The host composes the environment from it the way the
/// window did, against its own, which it was started with
/// ([`crate::grants::Power::Launch`]: the window's alone, or relayed by its host).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Launch {
    /// The program, by path or name.
    pub program: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    /// Where it starts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    /// The chat's own variables, in order: a later one of a name wins.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub set: Vec<(String, String)>,
    /// Variable names kept out of the chat, set or inherited.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub strip: Vec<String>,
    /// The person's own additions to what a chat is started with.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pass: Vec<String>,
    /// A declared harness's namespace, each variable judged on its own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub declared: Vec<String>,
    /// The harness it runs, whose own variables it keeps, by its word; none for a shell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub harness: Option<String>,
    /// The folder of purlis's git hooks its git is armed with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_hooks: Option<String>,
    /// Where its hooks report, and the chat's token they carry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reporting: Option<Reporting>,
    /// The confinement it runs in ([`Command::Confine`]), which then lives as long as the
    /// program does, whether or not the link that made it does (1.4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confinement: Option<String>,
    /// The chat's prompt key, which the window minted for it (1.60, #3369): set in its
    /// environment for its hooks, and kept by the host with the program for a window that takes
    /// it back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_key: Option<PromptKey>,
    /// **What of every pool's programs and files the chat's sandbox held as it started** (1.89),
    /// each path whole, where it started sandboxed: nothing the host does anything with but keep
    /// it with the program, for a window that takes the chat back
    /// ([`HeldProgram::pools_held`]). Absent from a window before 1.89.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pools_held: Option<Vec<String>>,
}

/// **A chat's prompt key** (1.60, #3369): 32 random bytes, written as hex, that its hooks key
/// the digests of its prompts by, and the window the digests of what it types into the chat.
/// One per chat, minted where the chat is composed: by the window for a launch of its own, by
/// the host for a start it composes. It is set in the chat's environment, never on its command
/// line; the host keeps it in memory alone, beside the program, and writes it to no record or
/// log. **Its `Debug` never shows the value.**
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PromptKey(String);

impl PromptKey {
    /// How many random bytes a key is.
    const BYTES: usize = 32;

    /// A fresh key from the operating system's generator, or why there is none.
    pub fn mint() -> std::io::Result<Self> {
        let mut bytes = [0u8; Self::BYTES];
        getrandom::fill(&mut bytes).map_err(std::io::Error::other)?;
        Ok(Self(
            bytes.iter().map(|byte| format!("{byte:02x}")).collect(),
        ))
    }

    /// The key `value` names, as a chat's environment or a peer carries it; none for an empty
    /// one.
    pub fn of(value: &str) -> Option<Self> {
        (!value.is_empty()).then(|| Self(value.to_owned()))
    }

    /// The value, for what must write it down: the chat's environment, and the digests keyed
    /// by it.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

/// Never prints the key.
impl std::fmt::Debug for PromptKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PromptKey(..)")
    }
}

/// The most skills a host says it armed one chat with (1.77, #4218): a set past it is said cut
/// to its first ones, never refused.
pub const MOST_ARMED_SKILLS: usize = 512;

/// The longest name and level of a skill a host says it armed a chat with.
pub const MOST_ARMED_SKILL_NAME: usize = 200;
const MOST_ARMED_SKILL_LEVEL: usize = 32;

/// **A skill a host armed a chat it composed with** (1.77, SK-15h, #4218): its name, as its
/// set names it, and its level's word (`built-in`, `project`, `workspace`, `persona`,
/// `installed`, `repo`), and nothing else. A level kept as a word, so a host that knows a level
/// this window does not costs only that one skill.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArmedSkill {
    pub name: String,
    pub level: String,
}

impl ArmedSkill {
    /// Whether it is one a host may say: a name and a level, each short, with no control
    /// character.
    pub fn fits(&self) -> bool {
        let said = |text: &str, most: usize| {
            !text.trim().is_empty() && text.len() <= most && !text.chars().any(char::is_control)
        };
        said(&self.name, MOST_ARMED_SKILL_NAME) && said(&self.level, MOST_ARMED_SKILL_LEVEL)
    }

    /// **`skills`, as a host says them and a window takes them**: each that fits, at most
    /// [`MOST_ARMED_SKILLS`] of them, in their order.
    pub fn bounded(skills: impl IntoIterator<Item = ArmedSkill>) -> Vec<ArmedSkill> {
        skills
            .into_iter()
            .filter(ArmedSkill::fits)
            .take(MOST_ARMED_SKILLS)
            .collect()
    }
}

/// **The skills a chat a host composed started without there** (1.81, SK-5d, #2977): the ones
/// its persona names that the host's machine does not have for the chat's harness (`missing`),
/// and the built-in ones the host's purlis has none of (`no_built_in`), each as the persona's
/// `skills:` list writes it. Names alone: it gives the chat nothing, and the window only says it.
///
/// 1.83 (#6078) adds the rest of what a chat on the window's machine is told it started without,
/// each as the host read it there: another workspace's skill its persona names whose workspace
/// the project lacks (`no_workspace`) or that lacks it (`not_in_its_workspace`), a plane skill
/// that could not be loaded (`broken`) or that the repo leaves out (`by_a_repo`), each with its
/// level and why, and a repo skill named like a built-in one (`beside_a_built_in`). Each new
/// list holds at most [`MOST_SKILLS_NOT_LOADED`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillsNotThere {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub no_built_in: Vec<String>,
    /// Another workspace's skill its persona names, where the project has no such workspace
    /// (1.83, SK-5b).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub no_workspace: Vec<String>,
    /// Another workspace's skill its persona names, where that workspace has none of the name
    /// (1.83, SK-5b).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub not_in_its_workspace: Vec<String>,
    /// A plane skill the chat would have loaded that could not be loaded there (1.83, SK-8).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub broken: Vec<SkillNotLoaded>,
    /// A plane skill the repo the chat works in leaves out there (1.83, SK-53).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub by_a_repo: Vec<SkillNotLoaded>,
    /// A skill of the repo the chat works in named like a built-in one, which its harness loads
    /// beside purlis's (1.83, SK-37).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub beside_a_built_in: Vec<String>,
}

/// The most of each kind a host says in 1.83's lists of [`SkillsNotThere`]: past it, the first.
pub const MOST_SKILLS_NOT_LOADED: usize = 64;

/// The longest why a host says of a skill that could not be loaded, in bytes: a longer one is
/// cut at a character's edge.
pub const MOST_SKILL_WHY: usize = 512;

/// **A skill a chat would have loaded that could not be loaded there** (1.83, SK-8, #6078): its
/// name (its folder's where it names none), its level's word as an [`ArmedSkill`]'s, whether it
/// is a local skill, and why, in the host's one sentence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillNotLoaded {
    pub name: String,
    pub level: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub local: bool,
    pub why: String,
}

impl SkillNotLoaded {
    /// **It as a host says it and a window takes it**: `None` where its name or level does not
    /// fit as an [`ArmedSkill`]'s does; its why without control characters, cut to
    /// [`MOST_SKILL_WHY`].
    fn bounded(self) -> Option<SkillNotLoaded> {
        if !(ArmedSkill {
            name: self.name.clone(),
            level: self.level.clone(),
        })
        .fits()
        {
            return None;
        }
        let mut why: String = self.why.chars().filter(|c| !c.is_control()).collect();
        if why.len() > MOST_SKILL_WHY {
            let mut at = MOST_SKILL_WHY;
            while !why.is_char_boundary(at) {
                at -= 1;
            }
            why.truncate(at);
        }
        Some(SkillNotLoaded { why, ..self })
    }
}

impl SkillsNotThere {
    /// **What a host says and a window takes of it**: each name that fits as an
    /// [`ArmedSkill`]'s does, at most [`MOST_ARMED_SKILLS`] of `missing` and `no_built_in` and
    /// [`MOST_SKILLS_NOT_LOADED`] of each other kind, in their order. `None` where nothing is
    /// left.
    #[must_use]
    pub fn bounded(self) -> Option<SkillsNotThere> {
        let fits = |name: &String| {
            !name.trim().is_empty()
                && name.len() <= MOST_ARMED_SKILL_NAME
                && !name.chars().any(char::is_control)
        };
        let names = |all: Vec<String>, most: usize| -> Vec<String> {
            all.into_iter().filter(fits).take(most).collect()
        };
        let not_loaded = |all: Vec<SkillNotLoaded>| -> Vec<SkillNotLoaded> {
            all.into_iter()
                .filter_map(SkillNotLoaded::bounded)
                .take(MOST_SKILLS_NOT_LOADED)
                .collect()
        };
        let bounded = SkillsNotThere {
            missing: names(self.missing, MOST_ARMED_SKILLS),
            no_built_in: names(self.no_built_in, MOST_ARMED_SKILLS),
            no_workspace: names(self.no_workspace, MOST_SKILLS_NOT_LOADED),
            not_in_its_workspace: names(self.not_in_its_workspace, MOST_SKILLS_NOT_LOADED),
            broken: not_loaded(self.broken),
            by_a_repo: not_loaded(self.by_a_repo),
            beside_a_built_in: names(self.beside_a_built_in, MOST_SKILLS_NOT_LOADED),
        };
        (bounded != SkillsNotThere::default()).then_some(bounded)
    }
}

/// Where a chat's hooks report, and the token they carry (1.2).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reporting {
    pub socket: String,
    pub token: String,
}

/// Never prints the token.
impl std::fmt::Debug for Reporting {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Reporting")
            .field("socket", &self.socket)
            .finish_non_exhaustive()
    }
}

/// **How far a [`Command::ReadFile`] may reach** (1.93): the chat's workspace alone, or anywhere
/// on the host, once the person answered an ask for that file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileReach {
    Workspace,
    Anywhere,
}

/// **A file a chat printed, as the host found it** (1.93, [`Command::ReadFile`]). `path` is
/// where it is on the host, every link resolved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "found", rename_all = "snake_case")]
pub enum FileRead {
    /// A plain file of text, `size` bytes long. `from_workspace` is its path from the chat's
    /// workspace, `/` between its parts, for one in it, and `home` that workspace, for an ask
    /// to name; `version` names it as it is now, so a read in pieces is of one file. With an
    /// `at`, the piece from there. From 1.97 a look (no `at`) reads only the file's first 8 KiB
    /// to tell it is text, and a piece only its own bytes, judged as text but for a character
    /// cut at its edges.
    Plain {
        path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from_workspace: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        home: Option<FileHome>,
        size: u64,
        version: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        piece: Option<FilePiece>,
    },
    /// Nothing is there, or the path cannot be read as one: no link.
    NotThere,
    /// Something is there that is not a plain file: a folder, a device, a pipe, a socket, or a
    /// file of the host's own system (`/proc`, `/sys`, `/dev`).
    NotPlain { path: String },
    /// A file that is not text, `size` bytes long: from 1.97, one whose first 8 KiB (a look)
    /// or whose piece holds a NUL byte or is not UTF-8 but for a character cut at its edges. A
    /// file with a NUL byte only later is linked, and its pieces joined are said to be binary.
    Binary { path: String, size: u64 },
    /// A file past [`MOST_FILE_READ`], `size` bytes long.
    TooLarge { path: String, size: u64 },
    /// A file outside the chat's workspace, asked with [`FileReach::Workspace`]: not read.
    Outside { path: String },
    /// A file the host keeps from its window (1.97, #7064), whatever the reach and whatever
    /// the person answered: in one of purlis's own folders there, a harness's sign-in, or one
    /// no chat there reads. Not read.
    Kept { path: String },
    /// A file the host could not tell whether it keeps from its window (1.97, #7064, #7077):
    /// the list of what it keeps could not be read whole, or a file with several names has
    /// more places to look through than it looks in. Not read, as a kept file is not.
    Unsure { path: String },
}

/// **What a chat counts as its own on the host** (1.93, [`FileRead::Plain`]): its workspace,
/// named, or the project for a chat at the project's root; and its folder there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileHome {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<String>,
    pub folder: String,
}

/// **A piece of a file** (1.93): its bytes from `at`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilePiece {
    pub at: u64,
    #[serde(with = "base64_bytes")]
    pub bytes: Vec<u8>,
}

/// What kind of program a session host holds. A later minor adds one (a browser, spec 2); a
/// host that does not know a kind refuses the command it came in as `malformed`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgramKind {
    /// A chat's harness.
    Harness,
    /// A shell, with no harness.
    Shell,
    /// A browser, which only purlis drives, watched through browser views (1.6).
    Browser,
    /// **A forge probe on a pool's runner** (1.108, #8288): a program the runner composes from
    /// a fixed script, judged by its exit code alone ([`crate::probe`]). Its start names the
    /// clone it pushes from ([`StartProgram::probe_clone`]) and the desktop's forge route
    /// ([`StartProgram::forge`]), and it runs only in a sandbox wired to that route.
    Probe,
}

/// What kind of view a client attaches: what its stream's snapshot and live bytes are. A
/// later minor adds one (a browser view, spec 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewKind {
    /// A terminal's bytes: the snapshot draws its scrollback, screen, cursor and modes.
    Terminal,
    /// A browser's frames (1.6): the snapshot is its latest frame, and the live bytes the frames
    /// after it, each one whole ([`crate::view::frames`]). Frames are made only while a browser
    /// view is attached.
    Browser,
    /// The frames of a browser's open DevTools (1.45, #2028), as a browser view's are: the
    /// window's alone ([`crate::grants::Power::Inspect`]), and only while they are open.
    Inspector,
}

/// What a browser view is to the person (1.6): it decides how many frames a second it is sent
/// when the attach names no `rate`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewRole {
    /// The view the person is looking at: every frame the browser makes.
    Focused,
    /// A small view at a glance (a tab's thumbnail, a row): about one frame a second.
    Thumbnail,
}

/// A subscription's cursor: for each device, the last `seq` the client holds of it (ADR 0066).
/// Empty is from the start.
pub type Since = BTreeMap<String, u64>;

/// What the host answers a command with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    /// The chats it holds: [`Command::List`].
    Chats(Vec<Chat>),
    /// The view it opened: [`Command::Attach`].
    Attached(Attached),
    /// The chat it started: 1.0's answer to [`Command::Start`].
    Started { chat: String },
    /// The hosted program it started: [`Command::StartProgram`], with its number in its project
    /// and its process, where the host says them (1.2).
    ProgramStarted {
        program: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        number: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        process: Option<u32>,
        /// Where the confinement the host composed for it is, named to the link the start came
        /// on, where the start asked for it by [`StartProgram::confinement`] (1.16). Boxed so the
        /// answer stays small; it is the same on the wire.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        confined: Option<Box<Confined>>,
        /// How its run is sandboxed, as the host applied it (1.29): the same record `programs`
        /// answers. Absent from a host before 1.29, whose window takes the run as sandboxed.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sandbox: Option<RunSandbox>,
        /// Its prompt key (1.60, #3369): the launch's, or the one the host minted for a start
        /// it composed. Absent for a program that has none, and from a host before 1.58.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        prompt_key: Option<PromptKey>,
        /// The skills the host armed it with, where the host composed it (1.77, #4218): absent
        /// for a launch the window composed, and from a host before 1.77. Boxed, so the answer
        /// that carries it stays as small as the rest.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        armed_skills: Option<Box<Vec<ArmedSkill>>>,
        /// The skills its persona names that it started without there, where the host composed
        /// it and some are missing (1.81, #2977): absent where none is, for a launch the window
        /// composed, and from a host before 1.81.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        skills_not_there: Option<Box<SkillsNotThere>>,
    },
    /// Whether a program is ready to be typed at: [`Command::Readiness`] (1.2).
    Readiness(Readiness),
    /// The number dealt: [`Command::Deal`] (1.3).
    Dealt { number: u32 },
    /// A held project's kept board, as the core says it: [`Command::Board`] (1.10).
    Board(serde_json::Value),
    /// What the home holds of its chats that the window should too, as the core says it:
    /// [`Command::TellHome`] (1.130). `null` where the host decides nothing.
    HomeHolds(serde_json::Value),
    /// One part of what the home alone masks: [`Command::HomeMasks`] (1.139).
    HomeMasks(GivenMasks),
    /// How the project stands at its home now: [`Command::OpenAtHome`] (1.131).
    AtHome(AtHome),
    /// The projects this host is the home of: [`Command::HomeProjects`] (1.131).
    HomeProjects(Vec<AtHome>),
    /// The programs a held project still has: [`Command::ProgramsOf`] (1.13).
    Programs(Vec<HeldProgram>),
    /// What a chat's prompt holds: [`Command::PromptOf`] (1.138).
    Prompt { holds: PromptHolds },
    /// Whether the line was typed, the prompt being empty: [`Command::TypeIfEmpty`] (1.138).
    TypedIfEmpty { typed: bool },
    /// The name this host gave itself as it started: [`Command::WhichHost`] (1.135).
    ThisHost { host: String },
    /// What a start came to, and the name of the host that says so, as [`Command::WhichHost`]
    /// answers it: [`Command::StartCameTo`] (1.135).
    StartCameTo { host: String, came_to: StartCameTo },
    /// The chats open in a held project: [`Command::OpenChatsOf`] (1.104).
    OpenChats(Vec<OpenChat>),
    /// The machine's build slots, who holds them and who waits: [`Command::BuildSlots`]
    /// (1.112).
    BuildSlots(BuildSlots),
    /// The asks the host holds now of the project the window named, each with its digest:
    /// [`Command::HoldAsks`] (1.115).
    AsksHeld(AsksNowHeld),
    /// What an answer to an ask came to: [`Command::Answer`] with `once` (1.115).
    AskAnswered(Box<AskAnswered>),
    /// The phones paired with this host: [`Command::Phones`] (1.116).
    Phones(Box<PhonesNow>),
    /// A pairing code's text: [`Command::PairPhone`] (1.116).
    PairingCode(PairingText),
    /// Where the confinement it started is: [`Command::Confine`] (1.4).
    Confined(Confined),
    /// The hosts held connections gave up on before an Allow, which the chat is told to retry:
    /// [`Command::ChangeReach`] (1.4).
    ReachChanged { retry: Vec<String> },
    /// What a confinement's board holds now: [`Command::ReachOf`] (1.4).
    Reach(ReachNow),
    /// The kill switch as it stands: [`Command::StopAll`], [`Command::Rearm`] and
    /// [`Command::KillSwitch`] (1.5).
    KillSwitch(KillSwitch),
    /// What a browser answered an act with: [`Command::Browse`] (1.11).
    Browsed(Box<crate::browsing::Browsed>),
    /// Who drives a browser now: [`Command::TakeOver`] and [`Command::HandBack`] (1.14).
    Driving { driver: crate::browsing::Driver },
    /// The confinements named to the link again, by id: [`Command::TakeBack`] (1.22).
    TakenBack { confinements: Vec<String> },
    /// The refs a transfer of code left (1.34): [`Command::TakeCode`] and
    /// [`Command::GiveCode`]; and those a repository holds (1.100): [`Command::HeadsHeld`].
    Code {
        heads: Vec<CodeRef>,
        /// What the host can do with code (1.109, #9345): answered to `heads_held` alone, and
        /// only to a link of [`KNOWS_TYPED_REFUSALS`] or later ([`Answer::said_to`]).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        abilities: Vec<Ability>,
    },
    /// What became of a folder whose work the window fetched (1.141): [`Command::LetFolderGo`].
    FolderLetGo { came_to: FolderCameTo },
    /// The wants a forge fetch left in the clone (1.113, #9362): [`Command::FetchForge`].
    ForgeFetched { held: Vec<ForgeWant> },
    /// What a host holds of a send that was cut off (1.114): [`Command::CodeResume`].
    Resume {
        bytes_held: u64,
        /// The SHA-256 of those bytes: of no bytes where it holds none.
        sha256: BundleSha256,
    },
    /// Where a conversation is kept, as its harness's declaration says it (1.44):
    /// [`Command::GiveConversation`].
    Conversation { file: String },
    /// The folder name of each clone a host holds in a workspace (1.51):
    /// [`Command::ClonesOf`]. And the `origin` URL of each that has one a forge reaches, by its
    /// folder name (1.54, [`KNOWS_CLONE_ORIGINS`]): the host's own word, which the window holds
    /// to its own rules before it uses any.
    Clones {
        repos: Vec<String>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        origins: BTreeMap<String, String>,
    },
    /// Every repository the host holds, by project and path: [`Command::ReposHeld`] (1.69).
    /// `unread` says, in sentences, what the host could not look through: a desktop takes the
    /// list as whole only where it is empty.
    ReposHeld {
        repos: Vec<RepoHeld>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        unread: Vec<String>,
    },
    /// How full the host's disk is, and what holds it: [`Command::DiskHeld`] (1.142).
    DiskHeld(DiskHeld),
    /// A turn's files are back: [`Command::UndoTurn`] (1.78). `edit` is the record of what was
    /// put back, the human edit the window keeps and tells the chat of, as the core writes it;
    /// `unmarked` why the turn could not be marked undone, if it could not.
    TurnUndone {
        edit: serde_json::Value,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unmarked: Option<String>,
    },
    /// A file a chat on the host printed, as [`Command::ReadFile`] found it (1.93). Boxed: a
    /// piece of it is up to [`MOST_FILE_PIECE`].
    File(Box<FileRead>),
    /// Nothing was written: these chats working there are not idle (1.78), each by its number on
    /// the host and how a sentence says what it is doing.
    UndoWaits { chats: Vec<UndoWaitsOn> },
    /// Whether the profile a runner keeps is signed in there, as its harness says:
    /// [`Command::KeepProfile`] (1.43).
    ProfileKept { standing: ProfileStanding },
    /// The profiles a runner keeps for the desktop on this link, by name:
    /// [`Command::KeptProfiles`] (1.57).
    Profiles { names: Vec<String> },
    /// The settings files a runner holds of a profile, a page at a time:
    /// [`Command::SettingsHeld`] (1.61).
    SettingsHeld {
        files: Vec<HeldSetting>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        more: bool,
    },
    /// Events follow, as [`Pushed`] frames: [`Command::Subscribe`].
    Subscribed,
    /// Where the host's own event log ends: [`Command::LogEnd`] (1.41).
    LogEnd { device: String, seq: u64 },
    /// What the window answered a grade a terminal asked for: [`Command::AskGrade`] (1.63).
    GradeAnswered(GradeAnswer),
    /// The runner a relayed link reached, as `<pool>/<runner>`: [`Command::RelayTo`] (1.48).
    RelayedTo { runner: String },
    /// The sign-in a runner started, by its number on this link: [`Command::StartSignIn`] (1.79).
    SignInStarted { sign_in: u32 },
    /// What a sign-in printed since it was last asked, on each of its outputs, and how it ended
    /// once all it printed was read: [`Command::SignInNext`] (1.79).
    SignInPrinted {
        #[serde(with = "base64_bytes", default, skip_serializing_if = "Vec::is_empty")]
        out: Vec<u8>,
        #[serde(with = "base64_bytes", default, skip_serializing_if = "Vec::is_empty")]
        err: Vec<u8>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ended: Option<SignInEnded>,
    },
    /// Done, with nothing to say.
    Done,
}

/// **A sign-in the desktop asks its runner to run** (1.79): [`Command::StartSignIn`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignInToStart {
    /// The desktop's profile, by the name the runner keeps it under for that desktop.
    pub profile: String,
    /// The plan it signs in to, where its harness serves several.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    pub by: SignInBy,
}

/// **How a sign-in over the link is driven** (1.79), as the runner's own `purlis profile
/// sign-in` is told: by the desktop, which reads what it prints for its steps
/// (`--until-input-ends`), or by the person, in a terminal the runner makes of a size
/// (`--in-own-terminal`), by the harness's own flow or its device-code flow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "way", rename_all = "snake_case")]
pub enum SignInBy {
    Driven,
    InOwnTerminal { cols: u16, rows: u16 },
    DeviceInOwnTerminal { cols: u16, rows: u16 },
}

/// **How a sign-in over the link ended** (1.79): its exit status, where it exited with one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignInEnded {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<i32>,
}

/// **The machine's build slots**, as [`Command::BuildSlots`] answers them (1.112, #9561):
/// how many there are, how wide each is, and every build the pool holds or keeps waiting,
/// holders first, then builds past their wait, then waiters in their places.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildSlots {
    pub slots: u32,
    pub width: u32,
    #[serde(default)]
    pub builds: Vec<SlottedBuild>,
}

/// **One build the host's pool holds or keeps waiting** (1.112, #9561).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlottedBuild {
    /// The pool's number for it, the same while it holds a slot, builds narrow or waits, and
    /// never another build's while the host runs: what a window keeps its row by.
    pub id: u64,
    /// The project its chat is in, as the link that asks holds it; none where that link does
    /// not hold it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// Its chat's number in that project; none where [`Self::project`] is none, so a chat of a
    /// project the asking link does not hold is not counted out to it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat: Option<u32>,
    /// What it is, one of a closed set (`cargo test`, `a build`): never a chat's own words.
    pub label: String,
    pub standing: BuildStanding,
    /// Its place in line, from 1, where it waits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<u32>,
    /// How many whole seconds it has held its slot, built narrow, or waited.
    pub for_secs: u64,
}

/// **Where a build stands in the host's pool** (1.112, #9561).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuildStanding {
    /// It holds a slot.
    Held,
    /// It waited its longest and builds at once, narrow.
    Narrow,
    /// It waits its turn.
    Waiting,
}

/// **One chat open in a held project**, as [`Command::OpenChatsOf`] answers it (1.104, H1.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenChat {
    /// Its chat's own id (ADR 0066), where its start named it; none where the host minted one,
    /// so no claim could be matched to it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat: Option<String>,
    /// Its number in its project.
    pub number: u32,
    /// The folder it stands in: where it started, where its start said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    /// Whether its program has ended: its tab is still open, and it holds no claim any more.
    #[serde(default)]
    pub ended: bool,
}

/// **What a start came to**, as the host that was sent it says ([`Command::StartCameTo`], 1.135).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartCameTo {
    /// It is still being started: ask again.
    Starting {},
    /// Its program ran, whether or not it still does, sandboxed so, as the host applied it.
    Ran { sandbox: RunSandbox },
    /// Nothing started, and nothing will: the host refuses that start if it comes now.
    Nothing {},
    /// This host cannot say: the start is not the asking window's, or it no longer knows.
    NotKnown {},
}

/// One program a held project still has, as [`Command::ProgramsOf`] answers it (1.13): what a
/// window that comes back takes it back by.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeldProgram {
    /// Its id in the host.
    pub program: String,
    /// What kind of program it is: a harness or a shell, or a browser to a link of 1.39 or
    /// later (#2025).
    pub kind: ProgramKind,
    /// Its number in its project; a browser has none, and is `0`.
    pub number: u32,
    /// Its process, while it runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub process: Option<u32>,
    /// The run its start began (ADR 0066), where its start said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    /// How it ended, where it has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit: Option<Exit>,
    /// The confinement it runs in, and where that is, where it runs in one (1.4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confined: Option<Confined>,
    /// The plan that confinement was started from, as the window that confined it sent it: what
    /// a window that comes back compares with the plan it would make now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<ConfinePlan>,
    /// How its run is sandboxed, as the host applied it (1.28). Absent from a host before 1.28,
    /// whose window takes the run as sandboxed and offers it a restart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sandbox: Option<RunSandbox>,
    /// The size its terminal is now; a browser's pages', in CSS pixels.
    pub cols: u16,
    pub rows: u16,
    /// Who drives it, where it is a browser (1.39, #2025): the lease the host holds, so a window
    /// that comes back draws it as it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub driver: Option<crate::browsing::Driver>,
    /// The note the window last kept of it in the host (1.39, #2025), where it kept one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<ProgramNote>,
    /// The identity of each login purlis performed in a browser, or the kept login it opened
    /// from, in order, each once (1.39, #2025): the host's own record, so a window that comes
    /// back knows every login it holds whatever its note says. One performed with no identity
    /// named is an empty one, which no note names.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub logins: Vec<String>,
    /// Its prompt key, as its start was given it (1.60, #3369): what a window that takes the
    /// chat back digests what it types into it under.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_key: Option<PromptKey>,
    /// The skills the host armed it with at its start, where the host composed it (1.77,
    /// #4218): what a window that takes the chat back lists. Absent from a host before 1.77.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub armed_skills: Option<Vec<ArmedSkill>>,
    /// The skills its persona names that it started without there, where the host composed it
    /// and some are missing (1.83, #6078): what a window that takes the chat back says on its
    /// tab. Absent from a host before 1.83.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skills_not_there: Option<SkillsNotThere>,
    /// What of every pool's programs and files its sandbox held as it started, as its launch
    /// said ([`Launch::pools_held`], 1.89): what a window that takes the chat back compares with
    /// what a start would hold now. Absent from a host before 1.89, and for a launch that said
    /// none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pools_held: Option<Vec<String>>,
    /// **The policy the chat started under, as its launch's `PURLIS_POLICY` spelled it** (1.105,
    /// #7729, R11): what a window that takes the chat back after it restarted holds the chat's
    /// forge route to, and what its Notice says. Taken from what the window launched it with,
    /// never from anything the chat sent. Absent from a host before 1.105, for a shell, and for a
    /// start this host composed: no recorded start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_policy: Option<String>,
}

/// The kill switch as the host holds it (1.5, ADR 0071).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KillSwitch {
    /// Every agent is stopped, and nothing starts until the window re-arms.
    pub stopped: bool,
    /// What the host has to say of the switch, when it has something: a stop it could not keep
    /// across its restart, or a state it could not read and so holds as stopped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// **It was stopped already when this stop came** (1.41, #2051): a runner stopped from its own
    /// command line, which its desktop's re-arm leaves stopped. Said only in answer to a stop.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub already: bool,
    /// **The runners this host's stop stopped, which its window's re-arm re-arms** (1.41,
    /// #2051), each `<pool>/<runner>`: what the window lists before it re-arms.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub runners: Vec<String>,
}

/// What a host said of a program it started ([`Client::start_program_told`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramStarted {
    pub program: String,
    /// Its number in its project.
    pub number: Option<u32>,
    /// Its process, while it runs.
    pub process: Option<u32>,
    /// Where the confinement the host composed for it is, where the start named one to this
    /// link (1.16).
    pub confined: Option<Confined>,
    /// How its run is sandboxed, as the host applied it, where the host says (1.29).
    pub sandbox: Option<RunSandbox>,
    /// Its prompt key, where it has one (1.60).
    pub prompt_key: Option<PromptKey>,
    /// The skills the host armed it with, where it composed it and says (1.77, #4218).
    pub armed_skills: Option<Vec<ArmedSkill>>,
    /// The skills its persona names that it started without there, where the host says some
    /// (1.81, #2977).
    pub skills_not_there: Option<SkillsNotThere>,
}

/// One chat, as [`Command::List`] lists it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chat {
    /// Its id, a ULID (ADR 0066).
    pub chat: String,
    /// The project it is in, by its stable id ([`Start::project`]).
    pub project: String,
    /// Where that project is on the host's machine. A hint to show a person, never a key: the
    /// same project is at another path on another machine (V76).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_path: Option<String>,
    /// What the window calls it, where it has a name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Its state as its hooks report it, as a snake_case word (`working`, `needs_you`, `idle`,
    /// `ended`); kebab-case is UI text only (V76). A word and not a closed set, so a later
    /// minor may add one.
    pub state: String,
    /// Its number in its project (1.2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<u32>,
    /// The run it is in (ADR 0066, 1.2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    /// What kind of hosted program it is, where it is not a chat's (1.6): a browser. Listed only
    /// to a link that speaks 1.6, so a client one version behind never takes one for a chat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<ProgramKind>,
    /// Who drives it, where it is a browser (1.14): the person from their take-over to their
    /// hand-back, so a window that comes back draws the browser as still theirs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub driver: Option<crate::browsing::Driver>,
}

/// Whether a hosted program is ready to be typed at (1.2): the terminal's line discipline and
/// the clock, never what the program wrote (ADR 0061).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Readiness {
    /// Whether its terminal still edits lines (canonical mode) rather than handing each key to
    /// the program; absent where the platform cannot say.
    pub edits_lines: Option<bool>,
    /// How long it has written nothing, in milliseconds.
    pub quiet_for_ms: u64,
}

/// **How a hosted program's run is sandboxed, as its host applied it** (1.28, #2636): read by
/// the host from what it started, the confinement it runs in and the program that wraps it,
/// never from anything a start said of itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunSandbox {
    /// It runs in no sandbox: no confinement holds it and nothing wraps it.
    Off,
    /// It runs in this sandbox, by its backend's word (`seatbelt`, `landlock`, `bubblewrap`),
    /// or `proxy` for one held by its confinement's proxy alone.
    By(String),
}

/// How a hosted program ended (1.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Exit {
    /// It exited with this code.
    Code(u32),
    /// A signal ended it, named as the system names it.
    Signal(String),
}

/// Why a view ended for good (1.2): no stream of it comes again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewEnd {
    /// Its program ended, and the view sent its last screen first.
    ProgramEnded,
    /// The client acknowledged more than it was sent.
    OverAcknowledged,
    /// The host closed it.
    Closed,
}

/// The view an attach opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attached {
    /// The view's number, which its stream's header carries ([`crate::view::ViewId`]).
    pub view: u32,
    /// The size its snapshot was drawn for.
    pub cols: u16,
    pub rows: u16,
    /// Its kind, in the answer to [`Command::AttachView`]. Absent from 1.0's answer to
    /// [`Command::Attach`], whose view is a terminal's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<ViewKind>,
    /// **How many lines of history the host keeps above those its snapshot drew** (1.71,
    /// #4742), as it attached: a terminal view attached with `history`. What a pane asks for as
    /// the person scrolls past the top. Absent where the snapshot drew all of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub older: Option<u32>,
}

/// A project a session host is the home of, or was asked to be (1.131, #10618).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtHome {
    /// The id the host holds it by.
    pub project: String,
    /// Its folder on the host's machine, resolved.
    pub path: String,
    pub stands: HomeStands,
}

/// How a project stands at its home (1.131).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HomeStands {
    /// Open.
    Open,
    /// Not opened: the person approves it first, having read what it contributes.
    Asks {
        /// What names exactly this contribution, for [`Command::OpenAtHome`]'s `approving`.
        digest: String,
        /// Whether it was never approved here, rather than having changed since it was.
        first: bool,
        /// What opening it would put in force, as the core says it.
        contributes: serde_json::Value,
    },
    /// Not open, and why.
    Closed { why: String },
}

/// Why the host refused a command: a code a program reads, and a sentence a person reads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[error("{why} ({code})")]
pub struct Refusal {
    pub code: String,
    pub why: String,
    /// **Its numbers and ids, for a program** (1.109, #9345): what its sentence says of them,
    /// read by code and never from the sentence. Absent where it has none. A window before 1.109
    /// ignores it and shows `why`; a relay before 1.109 drops it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Box<RefusalData>>,
}

impl Answer {
    /// **This answer, as a link of `version` is told it** (1.109, #9345): a link before
    /// [`KNOWS_TYPED_REFUSALS`] is told no ability, whoever said them, so a relay of this build
    /// tells an older window what a relay before 1.109 would have, which drops the field.
    #[must_use]
    pub fn said_to(self, version: Version) -> Answer {
        match self {
            Answer::Code { heads, .. } if version < KNOWS_TYPED_REFUSALS => Answer::Code {
                heads,
                abilities: Vec::new(),
            },
            // Only a link that knows the commands is told the host fetches (#9362): over a
            // relay before 1.113 the window never sends one to be refused.
            Answer::Code { heads, abilities } if version < FETCHES_FORGE => Answer::Code {
                heads,
                abilities: abilities
                    .into_iter()
                    .filter(|ability| {
                        *ability != Ability::FetchForge && *ability != Ability::CutsShallow
                    })
                    .collect(),
            },
            // Only a link that carries `take_code`'s `shallow` is told the host records a cut
            // (#9929): over a relay before 1.118 the field would be dropped on the way.
            Answer::Code { heads, abilities } if version < CUTS_SHALLOW => Answer::Code {
                heads,
                abilities: abilities
                    .into_iter()
                    .filter(|ability| *ability != Ability::CutsShallow)
                    .collect(),
            },
            answer => answer,
        }
    }
}

impl Refusal {
    /// **This refusal, as a link of `version` is told it** (1.109, #9345): a code of
    /// [`TYPED_REFUSALS`] is [`NOT_STARTED`] to a link before [`KNOWS_TYPED_REFUSALS`], as it
    /// was before, and its data goes. Its sentence stays. So is [`BUSY`] to a link before
    /// [`KNOWS_BUSY`] (1.110, #9352), and [`WRONG_OFFSET`] to one before [`KNOWS_RESUME`].
    #[must_use]
    pub fn said_to(self, version: Version) -> Refusal {
        let unknown = (self.code == BUSY && version < KNOWS_BUSY)
            || (self.code == WRONG_OFFSET && version < KNOWS_RESUME);
        if version >= KNOWS_TYPED_REFUSALS && !unknown {
            // A send's 128-bit id is no number to a link before it (#9353).
            return match self.data {
                Some(mut data)
                    if version < KNOWS_RESUME
                        && data.send_id.is_some_and(|id| u64::try_from(id.0).is_err()) =>
                {
                    data.send_id = None;
                    Refusal {
                        data: data.held(),
                        ..self
                    }
                }
                data => Refusal { data, ..self },
            };
        }
        let code = if unknown || TYPED_REFUSALS.contains(&self.code.as_str()) {
            NOT_STARTED.to_owned()
        } else {
            self.code
        };
        Refusal {
            code,
            why: self.why,
            data: None,
        }
    }

    /// Its data, or none.
    pub fn data(&self) -> RefusalData {
        self.data.as_deref().cloned().unwrap_or_default()
    }
}

/// **A refusal's numbers and ids** (1.109, #9345, [`Refusal::data`]): each one its code names,
/// the rest absent. A later minor may add some, which an older reader ignores.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefusalData {
    /// How many bytes it needs ([`NO_ROOM`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub needs: Option<u64>,
    /// How many bytes are free ([`NO_ROOM`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub free: Option<u64>,
    /// Why, as a word ([`MISSING_BASE`], [`LINK_STOPPED`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<RefusalReason>,
    /// The commits it is about ([`MISSING_BASE`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub oids: Vec<String>,
    /// The send that is running ([`BUSY`]), where it named itself ([`CodeHeld::send_id`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub send_id: Option<SendId>,
    /// How many bytes of the send the runner holds ([`WRONG_OFFSET`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes_held: Option<u64>,
    /// **What holds the disk** ([`NO_ROOM`], 1.140, #10752): the largest first, at most
    /// [`MOST_HOLDERS`], by kind and size alone. One that was not measured is left out.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holders: Vec<Holder>,
}

/// How many holders of a disk a refusal names ([`RefusalData::holders`]).
pub const MOST_HOLDERS: usize = 3;

/// **One kind of what holds a runner's disk, and how much** (1.140, #10752): never a path, a
/// folder, a branch or a project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Holder {
    pub kind: HolderKind,
    pub bytes: u64,
}

/// **How full a host's disk is, and what holds it** (1.142, #10756), as [`Command::DiskHeld`]
/// answers it: numbers and kinds, never a path, a folder, a branch or a project.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiskHeld {
    /// The bytes free on the disk its projects are on, where that could be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub free: Option<u64>,
    /// That disk's size in bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// What holds it, as it was measured last: absent while it never was. **A kind that is left out
    /// could not be measured**; one that holds nothing says 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holders: Option<Vec<Holder>>,
}

/// What holds a runner's disk, as a word ([`Holder`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HolderKind {
    /// The branch folders of its projects, with the build outputs in them.
    BranchFolders,
    /// The build outputs in its branch folders (1.142): part of [`HolderKind::BranchFolders`],
    /// never beside it in a sum. Said only in answer to [`Command::DiskHeld`].
    BuildOutputs,
    /// The package and compile caches of its projects.
    Caches,
    /// The rest of its projects: their clones, and what they keep.
    Repositories,
    /// Its profiles: their sign-ins and conversations.
    Profiles,
    /// A kind of a later minor this one does not know.
    #[serde(other)]
    Unknown,
}

impl RefusalData {
    /// This data in a refusal: none where it holds nothing.
    pub fn held(self) -> Option<Box<RefusalData>> {
        (self != RefusalData::default()).then(|| Box::new(self))
    }
}

/// **Why a refusal of 1.109 was said, as a word** ([`RefusalData::reason`], #9345).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RefusalReason {
    /// [`LINK_STOPPED`]: the runner is gone for good, removed outside purlis.
    Gone,
    /// [`LINK_STOPPED`]: the runner's machine presented another host key, CA or engine than the
    /// one trusted.
    HostKeyChanged,
    /// [`LINK_STOPPED`]: the runner's machine answers and refuses.
    Refused,
    /// [`MISSING_BASE`]: a commit the send needs is not held, or not with its history.
    Prerequisite,
    /// [`MISSING_BASE`]: the commits the bundle needs are held, the objects under them are not.
    Objects,
    /// A word of a later minor this one does not know.
    #[serde(other)]
    Unknown,
}

/// **What a runner's host can do with code**, as `heads_held` answers it (1.109, #9345,
/// [`Answer::Code`]): the window learns it from the answer it already asks for. A link before
/// 1.109 is told none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ability {
    /// It refuses a send of code with the typed refusals of 1.109 ([`KNOWS_TYPED_REFUSALS`]).
    TypedRefusals,
    /// It fetches from a forge into its quarantine (1.113, [`Command::FetchForge`]): said only
    /// to a link of [`FETCHES_FORGE`] or later.
    FetchForge,
    /// It keeps what an ended send brought and takes the rest ([`Command::CodeResume`], 1.114).
    Resumes,
    /// It records the commits a `take_code` names as cut, so a first send may be the tips alone
    /// (1.118, #9929): said only to a link of [`CUTS_SHALLOW`] or later.
    CutsShallow,
    /// An ability of a later minor this one does not know.
    #[serde(other)]
    Unknown,
}

/// What this build's host can do with code ([`Ability`]), as its `heads_held` answers it.
pub const ABILITIES: &[Ability] = &[
    Ability::TypedRefusals,
    Ability::FetchForge,
    Ability::Resumes,
    Ability::CutsShallow,
];

/// **What a host holds of a repository, and what it can do** (`heads_held`, 1.100 and 1.109):
/// [`Client::heads_held`]'s answer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HeadsHeld {
    pub heads: Vec<CodeRef>,
    pub abilities: Vec<Ability>,
}

/// What the host pushes to a client that subscribed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pushed {
    Event(Event),
    /// The events of `device` after `after` up to `resumes_at` are no longer kept: the stream
    /// carries on from `resumes_at`, and a client rebuilds what it built from them.
    ///
    /// **It carries no snapshot (V76).** A client that missed events and shows a chat's
    /// terminal attaches it again ([`Command::Attach`]): the view's own stream opens with the
    /// terminal's snapshot, so there is one way to get a screen back, for a fallen-behind view,
    /// a reconnect and a gap alike. Doing so is the client's duty.
    Missed {
        device: String,
        after: u64,
        resumes_at: u64,
    },
    /// A hosted program ended (1.2), with the run it was in where the host knows it. Its views
    /// end once they have sent what it wrote; it stays, with its last screen, until closed.
    Ended {
        program: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        run: Option<String>,
        exit: Exit,
    },
    /// A view on this link ended for good (1.2): no stream of it comes again, where a view that
    /// fell behind comes back at its next epoch. Pushed to the link the view is on, subscribed
    /// or not.
    ViewEnded {
        view: u32,
        why: ViewEnd,
    },
    /// A line a held project's chat's hooks wrote, admitted by the host (1.3): pushed, numbered
    /// `heard`, to the subscribed links that hold the project, which reply with
    /// [`Command::ReplyHeard`] where its kind takes a reply. It never carries the chat's token.
    Heard {
        project: String,
        heard: u64,
        line: serde_json::Value,
        /// The host records the line under the project as it holds it, so the reply's record
        /// of it names no project path (1.40, #3400). A host before 1.40 never says it.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        pathless: bool,
    },
    /// What a confinement's proxy did (1.4). Pushed only to a link that may confine
    /// ([`crate::grants::Power::Confine`]) and that the host named the confinement to (#2444):
    /// the link that made it, one a start's `confinement` named it to (1.16), and a window that
    /// took its chat back with [`Command::ProgramsOf`], or a relayed window's link that took it
    /// back with [`Command::TakeBack`] (1.22).
    Sandbox {
        confinement: String,
        #[serde(flatten)]
        told: SandboxTold,
    },
    /// One look of a project's auto-save did something (1.7): it `saved` the project, or only
    /// fetched, pushed or looked at a request; `moved_tree` when what it did moved files in the
    /// tree (a fast-forward, a save's rebase), so a client reads everything again, and only the
    /// git standing otherwise. Pushed only to a link that may save ([`crate::grants::Power::Save`])
    /// and holds the project.
    Saving {
        project: String,
        saved: bool,
        moved_tree: bool,
    },
    /// The host asks the window which chats are mid-turn in a workspace of a project it saves
    /// (1.7): a repo's auto-save waits for them (ADR 0051), and the turns are on the window's
    /// board. Pushed to the window's links only; answered with [`Command::MidTurn`].
    WhoIsMidTurn {
        question: u64,
        project: String,
        workspace: String,
    },
    /// **What the home of `project` holds moved** (1.136, #2226): the window asks for it with
    /// [`Command::TellHome`]. It says nothing of what moved. Pushed a few times a second at most, to
    /// the links that hold the project and tell its home ([`HOME_STOPS`]). One that a link has no
    /// room for is passed over, and the link keeps its events: it costs a moment, as the window asks
    /// again while a stop is under way.
    HomeMoved {
        project: String,
    },
    /// The link a relaying host reaches the other host over is down, and why (1.17, #2496):
    /// what the client has there, its chats and browsers among them, is on that other host,
    /// which this host is linking to again. Until [`Pushed::LinkBack`] every command it would
    /// send on is refused; nothing is sent later in its place. Pushed once for each time the
    /// link goes down, to every subscriber of the relaying host, and again while it is down
    /// each time `why` changes (#7134): a try to link again that failed for another reason
    /// than the one told. A client before that takes the second as the first.
    LinkDown {
        why: String,
        /// The other host answered with another key than the one pinned at its pairing (1.33,
        /// #2679): it is not linked again until the person removes it and adds it anew.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        key_changed: bool,
        /// The other host is gone for good (1.58, #4149): a Docker runner whose container Docker
        /// no longer lists, removed outside purlis. The relaying host does not link to it again
        /// on its own; until it is made again, each command that needs it tries once and is
        /// refused.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        gone: bool,
        /// The other host answers, but refuses (1.95, #7187): its sign-in, Docker or forwarding
        /// fails. The relaying host does not link to it again on its own; until something asks
        /// again, each command that needs it tries once and is refused. A window before 1.95
        /// ignores the field and reads it as any link that is down, which it waits on.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        refused: bool,
        /// The machine the other host is reached through presents another host key, CA or
        /// engine than the pinned one (1.95, #7187): a security stop, never linked again on
        /// its own; the person says it is all right in the pool's settings. A window before
        /// 1.95 ignores the field and reads it as any link that is down.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        host_key_changed: bool,
    },
    /// The link a relaying host reaches the other host over is back (1.17, #2496), with what the
    /// client's link stands on carried over to it: its views draw again, each from a snapshot.
    LinkBack {},
    /// The link a relaying host reaches the other host over could not hold `project` as what
    /// the client's link stands on was carried over to it, in the other host's words (1.30,
    /// #2645): the relaying host no longer holds it there for the client, and the other host
    /// refuses a command for it until the client holds it again. The relaying host's own word,
    /// pushed only to a link that holds the project, and never one the other host said.
    NotHeld {
        project: String,
        why: String,
    },
    /// The engine's download for browser `program`'s start has come to `done` bytes, of `total`
    /// where its server said (1.37, #2207): told a few times a second at most, and once more as
    /// it ends. Pushed only to a link of 1.37 or later that may start a browser
    /// ([`KNOWS_ENGINE_DOWNLOADS`]).
    EngineDownload {
        program: String,
        done: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        total: Option<u64>,
    },
    /// **How far forge fetch `send_id` has come** (1.113, #9362): `bytes` brought so far, and its
    /// phase. Numbers and a word alone, never what the forge wrote. Pushed to the link that asked
    /// for the fetch, and by a relaying host to the window alone ([`crate::grants::Power::Code`]).
    CodeFetchProgress {
        send_id: u64,
        bytes: u64,
        phase: FetchPhase,
    },
    /// **The runner is making room** for what this link asked, a send of code or a start, or has
    /// stopped (1.140, #10752). Pushed only to the link that asked, of [`MAKES_ROOM`] or later, and
    /// by a relaying host to the window alone.
    MakingRoom {
        going: bool,
    },
    /// **A terminal asks this window for a grade** (1.63, SK-61, #3241): pushed to one `local-ui`
    /// link that holds `project` on this host, which answers with [`Command::AnswerGrade`].
    GradeAsked {
        question: u64,
        project: String,
        /// Where the host holds it: two clones of one project are two places.
        project_path: String,
        ask: GradeAsk,
    },
    /// **Every ask the host holds, at a revision** (1.115, #9756): pushed to a link that follows
    /// them ([`Command::FollowAsks`]), which replaces what it had with it.
    Asks(AsksSnapshot),
    /// **One change to the asks the host holds** (1.115): pushed to a link that follows them, in
    /// the order the changes were made.
    AskChanged(AskChange),
    /// **Carry this answer out** (1.115): pushed to the window's link that gave the host the ask,
    /// which answers it on the chat's own hook and says how that ended
    /// ([`Command::AnswerCarried`]). This machine's own host's word alone: a relaying host hands
    /// on none a runner's host says.
    CarryAnswer(AnswerToCarry),
    /// **Deliver this message from a phone** (1.117, #9764): pushed to a window's link that holds
    /// the chat's project, which keeps it for the chat's next turn and says so
    /// ([`Command::MessageDelivered`]). This machine's own host's word alone, as
    /// [`Pushed::CarryAnswer`] is.
    DeliverMessage(crate::phones::MessageToDeliver),
    /// **Read this for a phone** (1.119, #9913): pushed to a window's link that holds the chat's
    /// project, which masks it and answers ([`Command::PhoneRead`]). This machine's own host's
    /// word alone, as [`Pushed::CarryAnswer`] is.
    ReadForAPhone(crate::phones::ReadForAPhone),
    /// **Show a phone this chat's screen** (1.124, #9918): pushed to a window's link that holds
    /// the chat's project, which masks it and sends it as it moves ([`Command::PhoneScreen`]).
    /// This machine's own host's word alone, as [`Pushed::CarryAnswer`] is.
    WatchForAPhone(crate::phones::WatchForAPhone),
    /// **No phone watches `watch` any more** (1.124, #9918): pushed to the link the watch was. As
    /// [`Pushed::WatchForAPhone`], this machine's own host's word alone.
    UnwatchForAPhone {
        watch: u64,
    },
    /// **Follow this chat's conversation for a phone** (1.127, #10351): pushed to a window's link
    /// that holds the chat's project, which masks what moves and sends it
    /// ([`Command::PhoneConversation`]). This machine's own host's word alone, as
    /// [`Pushed::CarryAnswer`] is.
    FollowForAPhone(crate::phones::FollowForAPhone),
    /// **No phone follows `follow` any more** (1.127, #10351): pushed to the link the follow was. As
    /// [`Pushed::FollowForAPhone`], this machine's own host's word alone.
    UnfollowForAPhone {
        follow: u64,
    },
    /// **Keep this mark a phone made** (1.120, #9757): pushed to a window's link that holds the
    /// ask's project, which notes it in the project's seen or snooze record and says so
    /// ([`Command::PhoneMarked`]). This machine's own host's word alone, as
    /// [`Pushed::CarryAnswer`] is.
    MarkForAPhone(crate::phones::MarkForAPhone),
    /// **Start this chat for a phone** (1.126, #9914): pushed to a window's link that holds its
    /// project, which starts it and says how that ended ([`Command::PhoneStarted`]). This
    /// machine's own host's word alone, as [`Pushed::CarryAnswer`] is.
    StartForAPhone(crate::phones::StartForAPhone),
    /// **Something of the phones paired with this host changed** (1.116, M82): one was removed,
    /// linked or let go. A client asks again ([`Command::Phones`]). Pushed to a link that
    /// subscribed, whose scope reads them and which speaks 1.116.
    PhonesChanged {},
    /// **Whether a paired phone has the person at its screen** (1.120, #9757): its app is in
    /// front and its link follows. Pushed to a link that subscribed, whose scope reads the phones
    /// and which speaks 1.120, as it subscribes where it is so and then as it moves. This
    /// machine's own host's word alone, as [`Pushed::PhonesChanged`] is.
    AtAPhone {
        at: bool,
    },
    /// **Stop this grade** (1.63): the link that asked for it has gone. Pushed to the link it was
    /// asked of.
    StopGrade {
        grade: String,
    },
    /// **One step of the grade this link asked for** (1.63). Pushed to that link alone.
    GradeStep {
        step: GradeStepTold,
    },
}

/// **Which copy of a skill a grade asked for from a terminal is of** (1.63): its level.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "at", rename_all = "snake_case")]
pub enum GradeLevel {
    Project { local: bool },
    Workspace { name: String, local: bool },
    Persona { name: String, local: bool },
}

/// **The grade a terminal asks about** (1.63): the skill's copy, and what its chats run on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GradeOf {
    pub level: GradeLevel,
    pub skill: String,
    /// The profile its chats run on: the project's default where none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// The model its chats run on: the profile's own where none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The outcome evals the person named, by id: none run unless named, as none run in the
    /// window's plan unless ticked.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evals: Vec<String>,
}

/// **What a terminal asks of a grade** (1.63).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GradeAsk {
    /// What grading it would run, as the window's plan says it.
    Plan { of: GradeOf },
    /// Start it, on `consent`, the digest [`GradePlanTold`] gave: refused where the plan changed.
    Start { of: GradeOf, consent: String },
}

/// **A grade's plan, as the window would start it** (1.63): what pressing Grade there consents to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GradePlanTold {
    /// The profile its chats run on, where one was found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// The model its chats run on, where the profile or the person names one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The sandbox's name its chats run under, where they can run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sandbox: Option<String>,
    /// Why no grade can run on this profile and model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused: Option<String>,
    /// The chats it runs.
    pub chats: u32,
    /// The token cap it stops at.
    pub token_cap: u64,
    /// The dollar limit it stops at, in millionths of a dollar.
    pub limit_micro_usd: u64,
    /// The grade running in the project now, by id: a start is refused while there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub running: Option<String>,
    /// The digest of what it grades, as the window read it: the terminal holds what it printed
    /// to this, so it never asks a yes for a plan other than the one that would run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graded: Option<String>,
    /// The digest of what it grades and on what terms: what a start names. `None` where there is
    /// nothing to grade.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub consent: Option<String>,
}

/// **The window's answer to a grade a terminal asked for** (1.63).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GradeAnswer {
    Plan(Box<GradePlanTold>),
    /// It started, as this grade.
    Started {
        grade: String,
    },
    /// It did not, in the window's words.
    Refused {
        why: String,
    },
}

/// **How a grade a terminal asked for ended** (1.63).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GradeEndTold {
    Whole,
    Stopped,
    ChatsDidNotStart,
    OverCap,
    OverLimit,
    SpendNotReported,
    Failed,
    /// The window running it went: the host's own word, never the window's.
    WindowGone,
}

/// **One step of a grade a terminal asked for** (1.63), as the window tells its own page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GradeStepTold {
    pub grade: String,
    pub ran: u32,
    pub of: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens: Option<u64>,
    /// What its chats have cost so far, in millionths of a dollar, where they said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_micro_usd: Option<u64>,
    /// How many of its chats asked the person something and were ended there.
    #[serde(default)]
    pub asked: u32,
    /// How it ended, once it has. Absent while it runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<GradeEndTold>,
    /// What the window says of its end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub said: Option<String>,
}

wire_words!(Command {
    List => "list",
    Attach => "attach",
    Detach => "detach",
    Write => "write",
    PromptOf => "prompt_of",
    TypeIfEmpty => "type_if_empty",
    Resize => "resize",
    Answer => "answer",
    HoldAsks => "hold_asks",
    AnswerCarried => "answer_carried",
    MessageDelivered => "message_delivered",
    PhoneSummary => "phone_summary",
    PhoneRead => "phone_read",
    PhoneScreen => "phone_screen",
    PhoneConversation => "phone_conversation",
    ForgetPhoneConversations => "forget_phone_conversations",
    PhoneMarked => "phone_marked",
    PhoneStarted => "phone_started",
    FollowAsks => "follow_asks",
    Phones => "phones",
    RemovePhone => "remove_phone",
    SetRoute => "set_route",
    PairPhone => "pair_phone",
    ConfirmPhone => "confirm_phone",
    CancelPairing => "cancel_pairing",
    SettlePhoneKey => "settle_phone_key",
    Stop => "stop",
    Start => "start",
    StartProgram => "start_program",
    AttachView => "attach_view",
    DetachView => "detach_view",
    Subscribe => "subscribe",
    Unsubscribe => "unsubscribe",
    HoldProject => "hold_project",
    LetGoOfProject => "let_go_of_project",
    Close => "close",
    Readiness => "readiness",
    Deal => "deal",
    DealtAlready => "dealt_already",
    ReplyHeard => "reply_heard",
    BoardMoved => "board_moved",
    TellHome => "tell_home",
    HomeMasks => "home_masks",
    OpenAtHome => "open_at_home",
    LeaveHome => "leave_home",
    HomeProjects => "home_projects",
    Board => "board",
    Confine => "confine",
    LetGoOfConfinement => "let_go_of_confinement",
    ChangeReach => "change_reach",
    ReachOf => "reach_of",
    StopAll => "stop_all",
    Rearm => "rearm",
    KillSwitch => "kill_switch",
    StartSaving => "start_saving",
    StopSaving => "stop_saving",
    FetchProject => "fetch_project",
    MidTurn => "mid_turn",
    Record => "record",
    Browse => "browse",
    ProgramsOf => "programs_of",
    WhichHost => "which_host",
    StartCameTo => "start_came_to",
    OpenChatsOf => "open_chats_of",
    BuildSlots => "build_slots",
    Quit => "quit",
    StandDown => "stand_down",
    TakeOver => "take_over",
    HandBack => "hand_back",
    BrowserInput => "browser_input",
    SizeBrowser => "size_browser",
    Inspect => "inspect",
    InspectorInput => "inspector_input",
    LogIn => "log_in",
    FillSecret => "fill_secret",
    TakeBack => "take_back",
    NameWindow => "name_window",
    LinkNow => "link_now",
    Unpair => "unpair",
    KeepProfile => "keep_profile",
    ForgetProfile => "forget_profile",
    StageProfileSettings => "stage_profile_settings",
    SettingsHeld => "settings_held",
    KeptProfiles => "kept_profiles",
    SignInRedirect => "sign_in_redirect",
    StartSignIn => "start_sign_in",
    SignInNext => "sign_in_next",
    SignInInput => "sign_in_input",
    EndSignIn => "end_sign_in",
    RelayTo => "relay_to",
    TakeCode => "take_code",
    GiveCode => "give_code",
    TakeConversation => "take_conversation",
    GiveConversation => "give_conversation",
    ClonesOf => "clones_of",
    ReposHeld => "repos_held",
    DiskHeld => "disk_held",
    HeadsHeld => "heads_held",
    LetFolderGo => "let_folder_go",
    FetchForge => "fetch_forge",
    CodeResume => "code_resume",
    CodeDrop => "code_drop",
    UndoTurn => "undo_turn",
    ReadFile => "read_file",
    CancelEngineDownload => "cancel_engine_download",
    NoteProgram => "note_program",
    NoteStrays => "note_strays",
    Hold => "hold",
    Hibernate => "hibernate",
    LogEnd => "log_end",
    AskGrade => "ask_grade",
    AnswerGrade => "answer_grade",
    GradeStep => "grade_step",
    AuditSkillChange => "audit_skill_change",
});

impl Command {
    /// What a scope must be granted to send this command ([`crate::grants`]). An answer's power
    /// depends on the ask, which only the host knows, so it is [`Power::Answer`] here and
    /// [`serve`] asks the host whether it is a secret's.
    pub fn power(&self) -> Power {
        match self {
            Command::List | Command::Readiness { .. } | Command::KillSwitch => Power::List,
            Command::Attach { .. }
            | Command::Detach { .. }
            | Command::AttachView { .. }
            | Command::DetachView { .. } => Power::View,
            Command::Write { .. } => Power::Write,
            Command::Resize { .. } => Power::Resize,
            Command::Answer { .. } => Power::Answer,
            Command::HoldAsks { .. }
            | Command::AnswerCarried { .. }
            | Command::MessageDelivered { .. }
            | Command::PhoneSummary { .. }
            | Command::PhoneRead { .. }
            | Command::PhoneScreen { .. }
            | Command::PhoneConversation { .. }
            | Command::ForgetPhoneConversations {}
            | Command::PhoneMarked { .. }
            | Command::PhoneStarted { .. } => Power::HoldAsks,
            Command::FollowAsks { .. } => Power::FollowAsks,
            Command::SetRoute { .. }
            | Command::PairPhone
            | Command::ConfirmPhone { .. }
            | Command::CancelPairing
            | Command::SettlePhoneKey { .. } => Power::LetPhonesIn,
            Command::Phones | Command::RemovePhone { .. } => Power::Phones,
            Command::Stop { .. } | Command::Close { .. } | Command::StopAll => Power::Stop,
            Command::Rearm => Power::Rearm,
            Command::Start(_) | Command::StartProgram(_) => Power::Start,
            Command::HoldProject { .. }
            | Command::LetGoOfProject { .. }
            | Command::Deal { .. }
            | Command::DealtAlready { .. } => Power::Hold,
            Command::StartSaving { .. }
            | Command::StopSaving { .. }
            | Command::FetchProject { .. }
            | Command::MidTurn { .. } => Power::Save,
            Command::ReplyHeard { .. } => Power::Heard,
            Command::BoardMoved { .. }
            | Command::Board { .. }
            | Command::PromptOf { .. }
            | Command::TypeIfEmpty { .. }
            | Command::TellHome { .. }
            | Command::HomeMasks { .. } => Power::Board,
            Command::OpenAtHome { .. } | Command::LeaveHome { .. } | Command::HomeProjects => {
                Power::Home
            }
            Command::Confine(_)
            | Command::LetGoOfConfinement { .. }
            | Command::ChangeReach { .. }
            | Command::ReachOf { .. } => Power::Confine,
            Command::Subscribe { .. } | Command::Unsubscribe => Power::Subscribe,
            Command::Record { .. } => Power::Record,
            Command::Browse { .. }
            | Command::TakeOver { .. }
            | Command::HandBack { .. }
            | Command::BrowserInput { .. }
            | Command::SizeBrowser { .. }
            | Command::CancelEngineDownload { .. } => Power::Browser,
            Command::LogIn { .. } | Command::FillSecret { .. } => Power::LogIn,
            Command::Inspect { .. } | Command::InspectorInput { .. } => Power::Inspect,
            Command::ProgramsOf { .. }
            | Command::WhichHost
            | Command::StartCameTo { .. }
            | Command::OpenChatsOf { .. }
            | Command::BuildSlots => Power::ProgramsOf,
            Command::NoteProgram { .. }
            | Command::NoteStrays { .. }
            | Command::Hold { .. }
            | Command::Hibernate { .. } => Power::Reattach,
            Command::Quit | Command::StandDown => Power::Quit,
            Command::TakeBack { .. } => Power::TakeBack,
            Command::NameWindow { .. } => Power::NameWindow,
            Command::LinkNow => Power::LinkNow,
            Command::Unpair => Power::Unpair,
            Command::KeepProfile(_)
            | Command::ForgetProfile { .. }
            | Command::StageProfileSettings(_)
            | Command::SettingsHeld { .. }
            | Command::KeptProfiles => Power::KeepProfile,
            Command::SignInRedirect { .. }
            | Command::StartSignIn(_)
            | Command::SignInNext { .. }
            | Command::SignInInput { .. }
            | Command::EndSignIn { .. } => Power::SignInRedirect,
            Command::RelayTo { .. } => Power::RelayTo,
            Command::TakeCode { .. }
            | Command::GiveCode { .. }
            | Command::TakeConversation { .. }
            | Command::GiveConversation { .. }
            | Command::ClonesOf { .. }
            | Command::ReposHeld
            | Command::DiskHeld { .. }
            | Command::HeadsHeld { .. }
            | Command::LetFolderGo { .. }
            | Command::FetchForge { .. }
            | Command::CodeResume { .. }
            | Command::CodeDrop { .. }
            | Command::UndoTurn { .. }
            | Command::ReadFile { .. } => Power::Code,
            Command::LogEnd => Power::EventLog,
            Command::AskGrade { .. } => Power::AskGrade,
            Command::AnswerGrade { .. } | Command::GradeStep { .. } => Power::RunGrade,
            Command::AuditSkillChange { .. } => Power::AuditSkillChange,
        }
    }
}

impl Command {
    /// **Whether it opens a browser from a kept login, or keeps one** (1.27, #2021): what only
    /// the window on its own device sends ([`crate::grants::Power::KeptLogin`]).
    pub fn uses_kept_login(&self) -> bool {
        match self {
            Command::StartProgram(start) => start.kept.is_some(),
            Command::LogIn { login, .. } => login.keep.is_some(),
            _ => false,
        }
    }

    /// **Whether it is about a browser**: one's start or view, an act of it, its driving, its
    /// login, or its engine's download (1.38, #2050): what a relaying host sends on only to a
    /// host of [`KNOWS_RELAYED_BROWSERS`] or later.
    pub fn is_about_a_browser(&self) -> bool {
        match self {
            Command::StartProgram(start) => start.kind == ProgramKind::Browser,
            Command::AttachView { kind, .. } => *kind == ViewKind::Browser,
            command => matches!(command.power(), Power::Browser | Power::LogIn),
        }
    }
}

impl Pushed {
    /// **The power a link needs to be pushed this** ([`crate::grants`]), or none for what every
    /// subscriber is pushed: a held project's hook lines need [`Power::Heard`], how saving it
    /// goes [`Power::Save`], and what a chat's sandbox did [`Power::Confine`].
    pub fn heard_with(&self) -> Option<Power> {
        match self {
            Pushed::Heard { .. } => Some(Power::Heard),
            Pushed::NotHeld { .. } => Some(Power::Hold),
            Pushed::Saving { .. } | Pushed::WhoIsMidTurn { .. } => Some(Power::Save),
            Pushed::HomeMoved { .. } => Some(Power::Board),
            Pushed::Sandbox { .. } => Some(Power::Confine),
            Pushed::GradeAsked { .. } | Pushed::StopGrade { .. } => Some(Power::RunGrade),
            Pushed::GradeStep { .. } => Some(Power::AskGrade),
            Pushed::Asks(_) | Pushed::AskChanged(_) => Some(Power::FollowAsks),
            Pushed::CarryAnswer(_)
            | Pushed::DeliverMessage(_)
            | Pushed::ReadForAPhone(_)
            | Pushed::WatchForAPhone(_)
            | Pushed::UnwatchForAPhone { .. }
            | Pushed::FollowForAPhone(_)
            | Pushed::UnfollowForAPhone { .. }
            | Pushed::MarkForAPhone(_)
            | Pushed::StartForAPhone(_) => Some(Power::HoldAsks),
            Pushed::PhonesChanged {} | Pushed::AtAPhone { .. } => Some(Power::Phones),
            Pushed::CodeFetchProgress { .. } | Pushed::MakingRoom { .. } => Some(Power::Code),
            Pushed::Event(_)
            | Pushed::EngineDownload { .. }
            | Pushed::Missed { .. }
            | Pushed::Ended { .. }
            | Pushed::ViewEnded { .. }
            | Pushed::LinkDown { .. }
            | Pushed::LinkBack {} => None,
        }
    }
}

wire_words!(Answer {
    Chats => "chats",
    Attached => "attached",
    Started => "started",
    ProgramStarted => "program_started",
    Readiness => "readiness",
    Dealt => "dealt",
    Board => "board",
    HomeHolds => "home_holds",
    HomeMasks => "home_masks",
    AtHome => "at_home",
    HomeProjects => "home_projects",
    Programs => "programs",
    Prompt => "prompt",
    TypedIfEmpty => "typed_if_empty",
    ThisHost => "this_host",
    StartCameTo => "start_came_to",
    OpenChats => "open_chats",
    Confined => "confined",
    ReachChanged => "reach_changed",
    Reach => "reach",
    KillSwitch => "kill_switch",
    Browsed => "browsed",
    Driving => "driving",
    TakenBack => "taken_back",
    Code => "code",
    FolderLetGo => "folder_let_go",
    ForgeFetched => "forge_fetched",
    Resume => "resume",
    Conversation => "conversation",
    Clones => "clones",
    ReposHeld => "repos_held",
    DiskHeld => "disk_held",
    TurnUndone => "turn_undone",
    File => "file",
    UndoWaits => "undo_waits",
    ProfileKept => "profile_kept",
    Profiles => "profiles",
    SettingsHeld => "settings_held",
    Subscribed => "subscribed",
    LogEnd => "log_end",
    GradeAnswered => "grade_answered",
    RelayedTo => "relayed_to",
    SignInStarted => "sign_in_started",
    SignInPrinted => "sign_in_printed",
    BuildSlots => "build_slots",
    AsksHeld => "asks_held",
    AskAnswered => "ask_answered",
    Phones => "phones",
    PairingCode => "pairing_code",
    Done => "done",
});

wire_words!(Frame {
    Call => "call",
    Reply => "reply",
    Pushed => "pushed",
    Ui => "ui",
});

wire_words!(Outcome {
    Ok => "ok",
    Refused => "refused",
});

wire_words!(Pushed {
    Event => "event",
    Missed => "missed",
    Ended => "ended",
    ViewEnded => "view_ended",
    Heard => "heard",
    Sandbox => "sandbox",
    Saving => "saving",
    WhoIsMidTurn => "who_is_mid_turn",
    HomeMoved => "home_moved",
    LinkDown => "link_down",
    LinkBack => "link_back",
    NotHeld => "not_held",
    EngineDownload => "engine_download",
    CodeFetchProgress => "code_fetch_progress",
    MakingRoom => "making_room",
    GradeAsked => "grade_asked",
    StopGrade => "stop_grade",
    GradeStep => "grade_step",
    Asks => "asks",
    AskChanged => "ask_changed",
    CarryAnswer => "carry_answer",
    DeliverMessage => "deliver_message",
    ReadForAPhone => "read_for_a_phone",
    WatchForAPhone => "watch_for_a_phone",
    UnwatchForAPhone => "unwatch_for_a_phone",
    FollowForAPhone => "follow_for_a_phone",
    UnfollowForAPhone => "unfollow_for_a_phone",
    MarkForAPhone => "mark_for_a_phone",
    StartForAPhone => "start_for_a_phone",
    PhonesChanged => "phones_changed",
    AtAPhone => "at_a_phone",
});

/// One event, in ADR 0066's envelope.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub v: u32,
    pub device_id: String,
    pub seq: u64,
    pub ulid: String,
    pub chat: Option<String>,
    pub run: Option<String>,
    pub parent_run: Option<String>,
    pub kind: String,
    pub body: serde_json::Value,
}

/// One frame of the control lane: the session protocol's, or the UI RPC's.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Frame {
    Call(Call),
    Reply(Reply),
    Pushed(Pushed),
    Ui(ui::Frame),
}

/// A command and the number its answer comes back under.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Call {
    pub id: u64,
    #[serde(flatten)]
    pub command: Command,
}

/// The answer to the call numbered `re`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reply {
    pub re: u64,
    #[serde(flatten)]
    pub outcome: Outcome,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Ok(Answer),
    Refused(Refusal),
}

impl Frame {
    pub(crate) fn to_bytes(&self) -> Bytes {
        Bytes::from(serde_json::to_vec(self).expect("a frame is always JSON"))
    }
}

/// Who a command came from, as the host's [`Host`] sees it.
pub struct Peer {
    scope: Scope,
    version: Version,
    opener: Opener,
    views: Views,
    /// This link's number in this process: never another link's, live or ended.
    link: u64,
    /// The link has ended ([`Host::link_ended`]).
    ended: std::sync::atomic::AtomicBool,
}

/// The number the next link [`serve`] serves is given.
static NEXT_LINK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

impl Peer {
    /// The scope the link was admitted as ([`crate::auth`]).
    pub fn scope(&self) -> Scope {
        self.scope
    }

    /// The version the link agreed on.
    pub fn version(&self) -> Version {
        self.version
    }

    /// **Which link this is**: a number no other link served in this process has, live or
    /// ended, so a host tells links apart by it, never by where a peer is in memory.
    pub fn link(&self) -> u64 {
        self.link
    }

    /// Whether the link has ended. Set before [`Host::link_ended`] is called, so a call the host
    /// finishes after that sees it, and undoes what it made for a link nobody holds.
    pub fn has_ended(&self) -> bool {
        self.ended.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// The link's views, of any kind: where an attach opens one ([`Views::open`]) and a detach
    /// closes it. Every one is closed when the link ends, before [`Host::link_ended`].
    pub fn views(&self) -> &Views {
        &self.views
    }

    /// What opens a stream on the link, for a host that holds its views itself
    /// ([`crate::view::Attacher::new`]).
    ///
    /// **One numberer of views per link.** A view's number is what a client tells its views
    /// apart by, so a link's views are numbered by [`Peer::views`] or by the host's own
    /// [`crate::view::Attacher`], never by both: a host that opens views itself on a link opens
    /// none through [`Peer::views`] on it.
    pub fn opener(&self) -> &Opener {
        &self.opener
    }
}

/// What answers the session protocol: the host (FD-5).
pub trait Host: Send + Sync + 'static {
    /// Answer one command. [`Command::Subscribe`] and [`Command::Unsubscribe`] never come
    /// here: they go to [`Host::subscribe`], and the link holds the subscription. Nor do 1.0's
    /// [`Command::Start`], [`Command::Attach`] and [`Command::Detach`]: they come as
    /// [`Command::StartProgram`], [`Command::AttachView`] and [`Command::DetachView`].
    fn call(
        &self,
        command: Command,
        peer: &Peer,
    ) -> impl Future<Output = Result<Answer, Refusal>> + Send;

    /// Whether `chat`'s ask `ask` elicits a secret, which only `local-ui` may answer (V75).
    /// A host that does not say is taken to say yes, so the check fails closed.
    fn elicits_a_secret(&self, chat: &str, ask: &str) -> impl Future<Output = bool> + Send {
        let _ = (chat, ask);
        async { true }
    }

    /// The link `peer` came on has ended (the client closed it, or died). By now every view
    /// [`Peer::views`] holds on it has been cancelled, and its stream ends where it is, whatever
    /// it had queued; what the link started runs on. Calls it sent may still be carried out
    /// after this ([`serve`]).
    fn link_ended(&self, peer: &Peer) -> impl Future<Output = ()> + Send {
        let _ = peer;
        async {}
    }

    /// A call `word` this host took up was answered: it `waited` behind the earlier calls of
    /// its lane first, then took `ran` to carry out. What a host says in its log of an answer
    /// that came late (#6437), so a slow one says which of the two held it.
    fn answered(&self, word: &'static str, waited: Duration, ran: Duration) {
        let _ = (word, waited, ran);
    }

    /// Every event after `since`, then each as it is written, until the receiver is dropped.
    fn subscribe(
        &self,
        since: Since,
        peer: &Peer,
    ) -> impl Future<Output = Result<mpsc::Receiver<Pushed>, Refusal>> + Send {
        let _ = (since, peer);
        async {
            Err(Refusal {
                code: UNKNOWN_COMMAND.into(),
                why: "this host keeps no events".into(),
                data: None,
            })
        }
    }
}

/// The most calls one link has in flight: taken up by the host and not yet answered, the
/// session protocol's and the UI RPC's together. Past it the host reads no further call from
/// the link until one is answered, so the rest wait in the link, whose own flow control holds
/// the client back: no call is refused or dropped for it, and the host holds a bounded number
/// of them. It matches [`crate::link::MOST_UNACCEPTED_STREAMS`], the link's other bound on
/// what one peer may leave open, and is far more than a window sends at once.
pub const MOST_CALLS_IN_FLIGHT: usize = 32;

/// Serve the session protocol, and the UI RPC beside it when `ui` is given, on a link the
/// host admitted, until the client closes it.
///
/// **A link's calls are answered side by side** (#1081), each on a task of its own, and each
/// answer is sent when it is ready: replies come in any order, matched by `re`. So a command
/// that waits (a `start` that waits on a harness) holds back neither another command's answer
/// nor a pushed event, and neither does a UI RPC command that waits (#1095).
///
/// **What has an order keeps it.** The commands about one chat are carried out one after
/// another, in the order they came: keystrokes are sent call after call without waiting for
/// each answer, and one must not overtake another. `subscribe` and `unsubscribe` keep theirs
/// too. Commands about different chats, and those about none (`list`, `start`), wait for
/// nobody. A client that needs one of those after another waits for the first one's answer.
///
/// **At most [`MOST_CALLS_IN_FLIGHT`] at once**, counting those waiting their chat's turn.
///
/// **When the link ends** (the client closes it, or dies and the transport closes), every view
/// on it is closed at once ([`Views::end`]) and the host is told ([`Host::link_ended`]).
///
/// **A command the host took up is carried out** even when its link ends first: `serve`
/// returns once each has finished, and what a link asked for is not undone by its closing (a
/// `start` cut off halfway would leave a chat nobody holds). A host that must stop at once
/// drops this future, which stops them where they wait.
pub async fn serve<H: Host>(
    mut link: Link,
    host: H,
    ui: Option<ui::Server>,
) -> Result<(), LinkError> {
    let peer = Arc::new(Peer {
        scope: link.scope(),
        version: link.version(),
        opener: link.opener(),
        views: Views::new(link.opener(), Limits::default()),
        link: NEXT_LINK.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        ended: std::sync::atomic::AtomicBool::new(false),
    });
    let host = Arc::new(host);
    let mut calls = Calls::default();
    let served = answer(&mut link, &host, &peer, ui::Serving::new(ui), &mut calls).await;
    // The client is gone: nobody watches its views, so they close now, not once a view's
    // queue has filled; then the host is told.
    peer.views().end();
    peer.ended.store(true, std::sync::atomic::Ordering::SeqCst);
    host.link_ended(&peer).await;
    // Nobody is left to hear these answers; the commands are carried out all the same.
    while calls.next().await.is_some() {}
    served
}

/// [`serve`]'s loop: read a call and start it, send an answer that is ready, push an event.
async fn answer<H: Host>(
    link: &mut Link,
    host: &Arc<H>,
    peer: &Arc<Peer>,
    mut ui: ui::Serving,
    calls: &mut Calls,
) -> Result<(), LinkError> {
    let mut events: Option<mpsc::Receiver<Pushed>> = None;
    // Each view of this link that ended for good unasked, told whether or not it subscribed.
    let mut view_ends = peer.views().ends();
    loop {
        let next = tokio::select! {
            frame = link.control().next(), if !calls.full() => Next::Frame(frame),
            Some(finished) = calls.next() => Next::Finished(finished),
            pushed = next_pushed(&mut events) => Next::Pushed(pushed),
            Some((view, why)) = next_view_end(&mut view_ends) => {
                Next::Pushed(Some(Pushed::ViewEnded { view: view.0, why }))
            }
        };
        let answer = match next {
            Next::Pushed(Some(pushed)) => Some(Frame::Pushed(pushed)),
            Next::Pushed(None) => {
                events = None;
                None
            }
            Next::Finished(Finished::Answered(frame)) => Some(frame),
            Next::Finished(Finished::Subscribed(id, Ok(receiver))) => {
                events = Some(receiver);
                Some(reply(id, Ok(Answer::Subscribed), peer.version()))
            }
            Next::Finished(Finished::Subscribed(id, Err(refusal))) => {
                Some(reply(id, Err(refusal), peer.version()))
            }
            Next::Finished(Finished::Unsubscribed(id)) => {
                events = None;
                Some(reply(id, Ok(Answer::Done), peer.version()))
            }
            Next::Frame(None) => return Ok(()),
            Next::Frame(Some(frame)) => {
                let frame = frame?;
                match serde_json::from_slice::<Frame>(&frame) {
                    Ok(Frame::Call(Call { id, command })) => {
                        let (host, peer) = (Arc::clone(host), Arc::clone(peer));
                        let (word, came) = (command.word(), Instant::now());
                        calls.take(
                            Lane::of(&command),
                            // Begun only once its lane's earlier calls are done.
                            Box::pin(async move {
                                let began = Instant::now();
                                let finished = carry_out(id, command, &*host, &peer).await;
                                host.answered(word, began - came, began.elapsed());
                                finished
                            }),
                        );
                        None
                    }
                    Ok(Frame::Ui(frame)) => match ui.answer(frame, peer) {
                        ui::Answered::Now(frame) => frame.map(Frame::Ui),
                        ui::Answered::Later(answer) => {
                            calls.take(
                                None,
                                Box::pin(
                                    async move { Finished::Answered(Frame::Ui(answer.await)) },
                                ),
                            );
                            None
                        }
                    },
                    // Only a host sends these; a client that does is ignored, not believed.
                    Ok(Frame::Reply(_) | Frame::Pushed(_)) => None,
                    Err(_) => unreadable_call(&frame),
                }
            }
        };
        if let Some(answer) = answer {
            link.control().send(answer.to_bytes()).await?;
        }
    }
}

/// Carry out one call: the grants' check first ([`refused`]), then the host.
async fn carry_out<H: Host>(id: u64, command: Command, host: &H, peer: &Peer) -> Finished {
    if let Some(refusal) = refused(&command, peer, host).await {
        return Finished::Answered(reply(id, Err(refusal), peer.version()));
    }
    match command {
        // The link holds the subscription, so its loop takes these two up when they finish.
        Command::Subscribe { since } => Finished::Subscribed(id, host.subscribe(since, peer).await),
        Command::Unsubscribe => Finished::Unsubscribed(id),
        // 1.0's words: carried out as the hosted-program commands, answered in their own.
        Command::Start(Start {
            project,
            workspace,
            harness,
        }) => {
            let start = Command::StartProgram(Box::new(StartProgram {
                workspace,
                harness,
                ..StartProgram::of(project, ProgramKind::Harness)
            }));
            let answer = host.call(start, peer).await.map(|answer| match answer {
                Answer::ProgramStarted { program, .. } => Answer::Started { chat: program },
                other => other,
            });
            Finished::Answered(reply(id, answer, peer.version()))
        }
        Command::Attach { chat } => {
            let attach = Command::AttachView {
                program: chat,
                kind: ViewKind::Terminal,
                role: None,
                rate: None,
                history: None,
            };
            let answer = host.call(attach, peer).await.map(|answer| match answer {
                Answer::Attached(attached) => Answer::Attached(Attached {
                    kind: None,
                    ..attached
                }),
                other => other,
            });
            Finished::Answered(reply(id, answer, peer.version()))
        }
        Command::Detach { chat, view } => {
            let detach = Command::DetachView {
                program: chat,
                view,
            };
            Finished::Answered(reply(id, host.call(detach, peer).await, peer.version()))
        }
        command => Finished::Answered(reply(id, host.call(command, peer).await, peer.version())),
    }
}

/// The frame that answers call `re` on a link of `to`: an answer and a refusal as that link is
/// told them ([`Answer::said_to`], [`Refusal::said_to`], #9345).
fn reply(re: u64, answer: Result<Answer, Refusal>, to: Version) -> Frame {
    Frame::Reply(Reply {
        re,
        outcome: match answer {
            Ok(answer) => Outcome::Ok(answer.said_to(to)),
            Err(refusal) => Outcome::Refused(refusal.said_to(to)),
        },
    })
}

/// What a call's task ends with.
// Nearly every one is an answer, and each lives only until its link sends it: boxing it would cost
// every call an allocation to save space in the two words a subscribe ends with.
#[allow(clippy::large_enum_variant)]
enum Finished {
    /// Its answer, ready to send.
    Answered(Frame),
    /// A `subscribe` the host answered: the link holds the receiver.
    Subscribed(u64, Result<mpsc::Receiver<Pushed>, Refusal>),
    /// An `unsubscribe`: the link lets go of the receiver.
    Unsubscribed(u64),
}

/// What a link's calls keep their order within ([`serve`]).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Lane {
    /// The commands about one hosted program (a chat is one).
    Program(String),
    /// `subscribe` and `unsubscribe`.
    Subscription,
    /// The replies to one line a held project's hooks wrote (1.3).
    Heard(u64),
    /// The window's answer and steps of one grade a terminal asked for (1.63).
    Grade(u64),
    /// The commands about one confinement (1.4).
    Confinement(String),
    /// The commands about one project's saving (1.7): a stop is never overtaken by the start
    /// before it.
    Saving(String),
    /// What the window asks the event log to write, in the order it asked (1.8).
    Record,
    /// The moves and reads of one held project's kept board, by the project (1.10).
    Board(String),
    /// The lists of one project's asks, by the project (1.115).
    Asks(String),
    /// The acts asked of one browser (1.11): in order among themselves, and never ahead of or
    /// behind its views, so a long wait for text holds up no view of it.
    Browsing(String),
    /// What is typed to one sign-in over the link, and its end (1.79): in the order typed. A
    /// read of what it printed waits for nobody.
    SignIn(u32),
}

impl Lane {
    /// The lane `command` keeps its order in, or `None` when it waits for nobody. An
    /// exhaustive `match`, so a command added later says which it is.
    fn of(command: &Command) -> Option<Lane> {
        match command {
            Command::List
            | Command::Start(_)
            | Command::StartProgram(_)
            | Command::HoldProject { .. }
            | Command::LetGoOfProject { .. }
            | Command::Deal { .. }
            | Command::DealtAlready { .. }
            | Command::StopAll
            | Command::Rearm
            | Command::KillSwitch
            | Command::MidTurn { .. }
            // A read of what the host already holds, which waits for no move (H1.1).
            | Command::OpenChatsOf { .. }
            // Nor a start still on its way: it is closed off as the host says it never came.
            | Command::WhichHost
            | Command::StartCameTo { .. }
            // As is the machine's build slots (#9561).
            | Command::BuildSlots
            // Each reads the project's folder, and the host's list keeps their order (1.131).
            | Command::OpenAtHome { .. }
            | Command::LeaveHome { .. }
            | Command::HomeProjects
            // Never behind the answer it ends the wait of (1.115), nor the message (1.117).
            | Command::AnswerCarried { .. }
            | Command::MessageDelivered { .. }
            // Nor the read a phone waits on (1.119), nor its mark (1.120), nor its start (1.126).
            | Command::PhoneRead { .. }
            | Command::PhoneMarked { .. }
            | Command::PhoneStarted { .. }
            // Nor the screen a phone watches (1.124).
            | Command::PhoneScreen { .. }
            // Nor a batch a phone's link has not taken, which holds up nothing else (1.127).
            | Command::PhoneConversation { .. }
            | Command::ForgetPhoneConversations {}
            // A read, and what waits for no other command (1.116).
            | Command::Phones
            | Command::RemovePhone { .. }
            | Command::SetRoute { .. }
            | Command::PairPhone
            | Command::ConfirmPhone { .. }
            | Command::CancelPairing
            | Command::SettlePhoneKey { .. }
            | Command::Quit
            | Command::StandDown
            | Command::TakeBack { .. }
            | Command::NameWindow { .. }
            | Command::LinkNow
            | Command::Unpair
            | Command::KeepProfile(_)
            | Command::ForgetProfile { .. }
            | Command::StageProfileSettings(_)
            | Command::SettingsHeld { .. }
            | Command::KeptProfiles
            | Command::SignInRedirect { .. }
            | Command::StartSignIn(_)
            // Waits a little for what a sign-in prints, holding up nothing typed to it.
            | Command::SignInNext { .. }
            | Command::RelayTo { .. }
            | Command::TakeCode { .. }
            | Command::GiveCode { .. }
            | Command::TakeConversation { .. }
            | Command::GiveConversation { .. }
            | Command::ClonesOf { .. }
            | Command::ReposHeld
            | Command::DiskHeld { .. }
            | Command::HeadsHeld { .. }
            | Command::LetFolderGo { .. }
            // Waits on the forge; and a drop is never behind the fetch it ends.
            | Command::FetchForge { .. }
            // Ends a send that is still coming, so never behind it.
            | Command::CodeResume { .. }
            | Command::CodeDrop { .. }
            | Command::UndoTurn { .. }
            // A read, which holds up nothing else.
            | Command::ReadFile { .. }
            // Waits on the window, which may be asked more meanwhile.
            | Command::AskGrade { .. }
            // A durable write, which holds up nothing else.
            | Command::AuditSkillChange { .. }
            // Never behind the start it cancels, which waits on the download.
            | Command::CancelEngineDownload { .. } => None,
            Command::Attach { chat: program }
            | Command::Detach { chat: program, .. }
            | Command::AttachView { program, .. }
            | Command::DetachView { program, .. }
            | Command::Write { chat: program, .. }
            // In the order it was asked among what is typed.
            | Command::PromptOf { chat: program, .. }
            | Command::TypeIfEmpty { chat: program, .. }
            | Command::Resize { chat: program, .. }
            | Command::Answer { chat: program, .. }
            | Command::Stop { chat: program }
            | Command::Close { program }
            | Command::Readiness { program }
            // A note follows what the window did to the program before it.
            | Command::NoteProgram { program, .. }
            | Command::NoteStrays { program }
            // A hold keeps its order with the stop that may follow it.
            | Command::Hold { program, .. }
            // A hibernation keeps its order with the close or stop that may follow it.
            | Command::Hibernate { program } => Some(Lane::Program(program.clone())),
            // A confinement's own commands keep their order: an Allow, then what it holds.
            Command::Confine(confine) => Some(Lane::Confinement(confine.confinement.clone())),
            Command::LetGoOfConfinement { confinement }
            | Command::ChangeReach { confinement, .. }
            | Command::ReachOf { confinement } => Some(Lane::Confinement(confinement.clone())),
            // Where the log ends is asked before the subscribe that starts from it (1.41).
            // And a follow of the asks comes on the subscription asked for before it (1.115).
            Command::Subscribe { .. }
            | Command::Unsubscribe
            | Command::LogEnd
            | Command::FollowAsks { .. } => Some(Lane::Subscription),
            // The later list of a project's asks is never overtaken by the one before it.
            Command::HoldAsks { project, .. } | Command::PhoneSummary { project, .. } => {
                Some(Lane::Asks(project.clone()))
            }
            // The replies to one line keep their order: a command's frames, one after another.
            Command::ReplyHeard { heard, .. } => Some(Lane::Heard(*heard)),
            // A grade's answer and its steps keep their order: its end comes last.
            Command::AnswerGrade { question, .. } | Command::GradeStep { question, .. } => {
                Some(Lane::Grade(*question))
            }
            Command::StartSaving { project }
            | Command::StopSaving { project }
            | Command::FetchProject { project } => Some(Lane::Saving(project.clone())),
            // A run's start before what is written under it.
            Command::Record { .. } => Some(Lane::Record),
            // A board's moves are made in the order the window made them, and a read of it
            // follows every move sent before it.
            // And what a window takes back follows them too (1.13). Where the project's home is still
            // starting its chats again, that answer waits for them, a third of a minute at most
            // (#10618), and the moves after it with it: until then the window does not know which chats
            // there are to move.
            Command::BoardMoved { project, .. }
            | Command::TellHome { project, .. }
            | Command::HomeMasks { project, .. }
            | Command::Board { project }
            | Command::ProgramsOf { project } => Some(Lane::Board(project.clone())),
            // A login is one more of the browser's acts, in their order.
            Command::Browse { program, .. }
            | Command::LogIn { program, .. }
            | Command::FillSecret { program, .. } => {
                Some(Lane::Browsing(program.clone()))
            }
            // The person's take-over, input and hand-back keep their order with each other and
            // with the browser's views, never waiting behind an act in flight, which the
            // take-over cuts.
            Command::TakeOver { program }
            | Command::HandBack { program }
            | Command::BrowserInput { program, .. }
            | Command::SizeBrowser { program, .. }
            | Command::Inspect { program, .. }
            | Command::InspectorInput { program, .. } => Some(Lane::Program(program.clone())),
            // What is typed to a sign-in reaches it in order, and its end after it.
            Command::SignInInput { sign_in, .. } | Command::EndSignIn { sign_in } => {
                Some(Lane::SignIn(*sign_in))
            }
        }
    }
}

type Work = BoxFuture<'static, Finished>;

/// The calls one link has in flight: each running on a task of its own, and behind each lane's
/// running call, the later ones of that lane in the order they came.
#[derive(Default)]
struct Calls {
    running: JoinSet<(Option<Lane>, Finished)>,
    /// A lane is here while one of its calls runs, with those waiting their turn behind it.
    waiting: HashMap<Lane, VecDeque<Work>>,
    in_flight: usize,
}

impl Calls {
    fn full(&self) -> bool {
        self.in_flight >= MOST_CALLS_IN_FLIGHT
    }

    /// Take up one call: run it now, or behind its lane's earlier ones.
    fn take(&mut self, lane: Option<Lane>, work: Work) {
        self.in_flight += 1;
        let Some(lane) = lane else {
            return self.run(None, work);
        };
        match self.waiting.get_mut(&lane) {
            Some(behind) => behind.push_back(work),
            None => {
                self.waiting.insert(lane.clone(), VecDeque::new());
                self.run(Some(lane), work);
            }
        }
    }

    fn run(&mut self, lane: Option<Lane>, work: Work) {
        self.running.spawn(async move { (lane, work.await) });
    }

    /// The next call to finish, or `None` when none is in flight. Its lane's next call starts.
    /// A host that panicked answering a call panics here, as it did when `serve` answered each
    /// call itself: the link ends, and nothing is answered in the host's name.
    async fn next(&mut self) -> Option<Finished> {
        let (lane, finished) = match self.running.join_next().await? {
            Ok(done) => done,
            Err(gone) => match gone.try_into_panic() {
                Ok(panic) => std::panic::resume_unwind(panic),
                // Stopped with the runtime: nothing of this link runs on.
                Err(_) => {
                    self.waiting.clear();
                    self.in_flight = self.running.len();
                    return None;
                }
            },
        };
        self.in_flight -= 1;
        if let Some(lane) = lane {
            match self.waiting.get_mut(&lane).and_then(VecDeque::pop_front) {
                Some(work) => self.run(Some(lane), work),
                None => {
                    self.waiting.remove(&lane);
                }
            }
        }
        Some(finished)
    }
}

/// Why `peer` may not send `command`, by [`crate::grants`]' table, or `None` when it may. Asked
/// once, here, before any host hears of the command.
async fn refused<H: Host>(command: &Command, peer: &Peer, host: &H) -> Option<Refusal> {
    let scope = peer.scope();
    let word = command.word();
    if let Command::Rearm = command
        && !scope.may(Power::Rearm)
    {
        return Some(Refusal {
            code: NOT_ALLOWED.into(),
            why: format!(
                "re-arming the kill switch is done in purlis's window only; a `{scope}` link may \
                 stop every agent, never re-arm"
            ),
            data: None,
        });
    }
    if !scope.may(command.power()) {
        return Some(Refusal {
            code: NOT_ALLOWED.into(),
            why: format!("a `{scope}` link may not `{word}`"),
            data: None,
        });
    }
    let a_browser = match command {
        Command::StartProgram(start) => start.kind == ProgramKind::Browser,
        Command::AttachView { kind, .. } => *kind == ViewKind::Browser,
        _ => false,
    };
    // A kept login is the window's alone, on its own device (1.27, 1.38).
    if command.uses_kept_login() && !scope.may(Power::KeptLogin) {
        return Some(Refusal {
            code: NOT_ALLOWED.into(),
            why: format!(
                "a kept login is opened and kept from purlis's window on its own device only, \
                 and this link is `{scope}`"
            ),
            data: None,
        });
    }
    // A note kept for the window is the window's alone, as taking programs back is (1.39).
    if let Command::StartProgram(start) = command
        && start.note.is_some()
        && !scope.may(Power::Reattach)
    {
        return Some(Refusal {
            code: NOT_ALLOWED.into(),
            why: format!(
                "a program's note is kept for purlis's window only, and this link is `{scope}`"
            ),
            data: None,
        });
    }
    if matches!(
        command,
        Command::AttachView {
            kind: ViewKind::Inspector,
            ..
        }
    ) && !scope.may(Power::Inspect)
    {
        return Some(Refusal {
            code: NOT_ALLOWED.into(),
            why: format!(
                "DevTools are opened and watched from purlis's window on its own device only, and \
                 this link is `{scope}`"
            ),
            data: None,
        });
    }
    if a_browser && !scope.may(Power::Browser) {
        return Some(Refusal {
            code: NOT_ALLOWED.into(),
            why: format!(
                "a browser is started and watched from purlis's window only, and this link is \
                 `{scope}`"
            ),
            data: None,
        });
    }
    if let Command::StartProgram(start) = command
        && start.launch.is_some()
        && !scope.may(Power::Launch)
    {
        return Some(Refusal {
            code: NOT_ALLOWED.into(),
            why: format!(
                "a start the window composed is taken from purlis's window, or its host's relay, \
                 only, and this link is `{scope}`"
            ),
            data: None,
        });
    }
    if let Command::StartProgram(start) = command
        && start
            .launch
            .as_ref()
            .is_some_and(|launch| launch.harness.is_some())
        && !scope.may(Power::LaunchAHarness)
    {
        return Some(Refusal {
            code: NOT_ALLOWED.into(),
            why: format!(
                "a chat's harness on this host is started by its names, composed here with this \
                 machine's own sandbox, and never from a launch a `{scope}` link hands it"
            ),
            data: None,
        });
    }
    if let Command::StartProgram(start) = command
        && (start.confinement.is_some() || !start.alone.is_empty())
        && !scope.may(Power::Confine)
    {
        return Some(Refusal {
            code: NOT_ALLOWED.into(),
            why: format!(
                "a chat's confinement is named to purlis's window, or its host's relay, only, and \
                 this link is `{scope}`"
            ),
            data: None,
        });
    }
    if let Command::StartProgram(start) = command
        && (start.tools_allowed.is_some() || start.tools_allowed_lines.is_some())
        && !scope.may(Power::Confine)
    {
        return Some(Refusal {
            code: NOT_ALLOWED.into(),
            why: format!(
                "what the person allowed of a persona's tools is named by purlis's window, or \
                 its host's relay, only, and this link is `{scope}`"
            ),
            data: None,
        });
    }
    if let Command::StartProgram(start) = command
        && start.profile_held.is_some()
        && !scope.may(Power::Confine)
    {
        return Some(Refusal {
            code: NOT_ALLOWED.into(),
            why: format!(
                "the settings a chat's profile was last kept with are named by purlis's window, \
                 or its host's relay, only, and this link is `{scope}`"
            ),
            data: None,
        });
    }
    if let Command::StartProgram(start) = command
        && start.plane_skills.is_some()
        && !scope.may(Power::Confine)
    {
        return Some(Refusal {
            code: NOT_ALLOWED.into(),
            why: format!(
                "whether the plane's skills reach a chat is named by purlis's window, or its \
                 host's relay, only, and this link is `{scope}`"
            ),
            data: None,
        });
    }
    if let Command::StartProgram(start) = command
        && start.without_sandbox
        && !scope.may(Power::OptOut)
    {
        return Some(Refusal {
            code: NOT_ALLOWED.into(),
            why: format!(
                "a chat is started without the sandbox only from purlis's window, and this link \
                 is `{scope}`"
            ),
            data: None,
        });
    }
    if let Command::Answer { chat, ask, .. } = command
        && !scope.may(Power::AnswerASecret)
        && host.elicits_a_secret(chat, ask).await
    {
        return Some(Refusal {
            code: NOT_ALLOWED.into(),
            why: format!(
                "this ask elicits a secret, which is answered in purlis's window only, and \
                 this link is `{scope}`"
            ),
            data: None,
        });
    }
    None
}

enum Next {
    Frame(Option<Result<Bytes, LinkError>>),
    Finished(Finished),
    Pushed(Option<Pushed>),
}

async fn next_view_end(
    ends: &mut Option<mpsc::UnboundedReceiver<(crate::view::ViewId, ViewEnd)>>,
) -> Option<(crate::view::ViewId, ViewEnd)> {
    match ends {
        Some(ends) => ends.recv().await,
        None => std::future::pending().await,
    }
}

async fn next_pushed(events: &mut Option<mpsc::Receiver<Pushed>>) -> Option<Pushed> {
    match events {
        Some(events) => events.recv().await,
        None => std::future::pending().await,
    }
}

/// A frame this host cannot read. A call it can find the number of is refused, so the client
/// hears why and the link carries on: a command from a later minor is [`UNKNOWN_COMMAND`]. Any
/// other is a frame kind from a later version, and is ignored.
fn unreadable_call(frame: &[u8]) -> Option<Frame> {
    let value: serde_json::Value = serde_json::from_slice(frame).ok()?;
    let call = value.get("call")?;
    let id = call.get("id")?.as_u64()?;
    let word = call.get("command").and_then(|c| c.as_str());
    let refusal = match word {
        Some(word) if COMMANDS.contains(&word) => Refusal {
            code: MALFORMED.into(),
            why: format!("a `{word}` command this host cannot read"),
            data: None,
        },
        Some(word) => Refusal {
            code: UNKNOWN_COMMAND.into(),
            why: format!("this host does not know the command `{word}`"),
            data: None,
        },
        None => Refusal {
            code: MALFORMED.into(),
            why: "a call that names no command".into(),
            data: None,
        },
    };
    Some(Frame::Reply(Reply {
        re: id,
        outcome: Outcome::Refused(refusal),
    }))
}

/// Why a call got no answer.
#[derive(Debug, thiserror::Error)]
pub enum CallError {
    /// The host refused it.
    #[error(transparent)]
    Refused(#[from] Refusal),
    /// The link ended before the answer came.
    #[error("the link ended before the host answered: {0}")]
    Closed(String),
    /// The host answered with something that is not an answer to this command.
    #[error("the host answered {0}, which is not an answer to this command")]
    Unexpected(String),
}

impl CallError {
    /// The host's refusal, when that is what this is.
    pub fn refusal(&self) -> Option<&Refusal> {
        match self {
            CallError::Refused(refusal) => Some(refusal),
            _ => None,
        }
    }
}

/// What a client asks its link's driver to do.
pub(crate) enum Ask {
    Session(Command, oneshot::Sender<Result<Answer, CallError>>),
    Ui(ui::Ask),
    /// End the link, whoever still holds the client ([`Client::end_link`]).
    End,
}

/// The client's end of the session protocol: calls from any task, answered in any order.
pub struct Client {
    asks: mpsc::UnboundedSender<Ask>,
    version: Version,
    build: Option<Build>,
    scope: Scope,
}

/// What a subscription brings a client, in order: each thing the host pushed, and word of
/// where the client fell behind ([`Told`]). It holds [`MOST_EVENTS_QUEUED`] of them at the
/// most, or what [`Client::holding`] was given.
pub type Events = mpsc::Receiver<Told>;

/// What a client reads from its [`Events`].
///
/// This is the client's own word to its reader, made on the client's side of the link: it is
/// not a frame, and nothing of it crosses the wire.
// Nearly every one is the large variant, an event: boxing it would cost an allocation an event
// to save space in the one word of falling behind a queue ever holds.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum Told {
    /// What the host pushed.
    Pushed(Pushed),
    /// The reader fell behind: it left more unread than the queue holds, so the client let go
    /// of the subscription ([`Command::Unsubscribe`]) and kept nothing after `since`, which
    /// is, for each device, the last `seq` this queue did keep (or the one the subscription
    /// was made from, for a device nothing was kept of). Every event after it is what was
    /// missed, and [`Client::subscribe`] from `since` brings each of them back, or the host's
    /// word that it no longer keeps some ([`Pushed::Missed`]). Never a silent gap, and never
    /// a queue that grows (#1081).
    FellBehind { since: Since },
}

/// The most events a client's queue holds for a reader that is not reading. A burst that a
/// reader takes a moment over fits; a reader that has stopped holds this many and no more. It
/// counts events, each of which is one control frame
/// ([`crate::link::MOST_CONTROL_FRAME_BYTES`] at the most).
pub const MOST_EVENTS_QUEUED: usize = 1024;

impl Client {
    /// Speak the session protocol on `link`. Answers with the client, the streams the host
    /// opens (each attach's view, [`crate::view::Viewer::accept`]), and the events it pushes
    /// once subscribed.
    pub fn new(link: Link) -> (Client, Acceptor, Events) {
        Client::holding(link, MOST_EVENTS_QUEUED)
    }

    /// [`Client::new`], with a queue that holds `most_events` (one at the least) for a reader
    /// that is not reading, where [`Client::new`] holds [`MOST_EVENTS_QUEUED`].
    pub fn holding(mut link: Link, most_events: usize) -> (Client, Acceptor, Events) {
        let views = link.acceptor();
        let (asks, asked) = mpsc::unbounded_channel();
        let (pushed, events) = Subscribed::queue(most_events);
        let client = Client {
            asks,
            version: link.version(),
            build: link.build().cloned(),
            scope: link.scope(),
        };
        tokio::spawn(drive(link, asked, pushed));
        (client, views, events)
    }

    /// The version the link agreed on.
    pub fn version(&self) -> Version {
        self.version
    }

    /// **The build the host says it is** ([`Link::build`], #10478).
    pub fn build(&self) -> Option<&Build> {
        self.build.as_ref()
    }

    /// The scope the link was admitted as.
    pub fn scope(&self) -> Scope {
        self.scope
    }

    /// **Ends the link now, whoever still holds this client**: the host sees it close, what its
    /// [`Events`] brought ends, and every call waiting or made after is answered that it closed.
    pub fn end_link(&self) {
        let _ = self.asks.send(Ask::End);
    }

    /// Send one command and wait for its answer.
    pub async fn call(&self, command: Command) -> Result<Answer, CallError> {
        let (reply, answer) = oneshot::channel();
        self.asks
            .send(Ask::Session(command, reply))
            .map_err(|_| CallError::Closed("the link is closed".into()))?;
        answer
            .await
            .map_err(|_| CallError::Closed("the link is closed".into()))?
    }

    pub async fn list(&self) -> Result<Vec<Chat>, CallError> {
        match self.call(Command::List).await? {
            Answer::Chats(chats) => Ok(chats),
            other => Err(unexpected(&other)),
        }
    }

    pub async fn attach(&self, chat: &str) -> Result<Attached, CallError> {
        match self.call(Command::Attach { chat: chat.into() }).await? {
            Answer::Attached(attached) => Ok(attached),
            other => Err(unexpected(&other)),
        }
    }

    pub async fn detach(&self, chat: &str, view: u32) -> Result<(), CallError> {
        self.done(Command::Detach {
            chat: chat.into(),
            view,
        })
        .await
    }

    pub async fn write(&self, chat: &str, bytes: &[u8]) -> Result<(), CallError> {
        self.done(Command::Write {
            chat: chat.into(),
            bytes: bytes.to_vec(),
            whose: None,
        })
        .await
    }

    pub async fn resize(&self, chat: &str, cols: u16, rows: u16) -> Result<(), CallError> {
        self.done(Command::Resize {
            chat: chat.into(),
            cols,
            rows,
        })
        .await
    }

    /// 1.0's `answer`, which names nothing it was given on: every host refuses it.
    pub async fn answer(&self, chat: &str, ask: &str, answer: &str) -> Result<(), CallError> {
        self.done(Command::Answer {
            chat: chat.into(),
            ask: ask.into(),
            answer: answer.into(),
            once: None,
        })
        .await
    }

    /// **Answers chat `chat`'s ask `ask` with `answer`, once** (1.115, #9756).
    pub async fn answer_once(
        &self,
        chat: u32,
        ask: &str,
        answer: &str,
        once: AnswerOnce,
    ) -> Result<AskAnswered, CallError> {
        let command = Command::Answer {
            chat: chat.to_string(),
            ask: ask.into(),
            answer: answer.into(),
            once: Some(Box::new(once)),
        };
        match self.call(command).await? {
            Answer::AskAnswered(answered) => Ok(*answered),
            other => Err(CallError::Unexpected(other.word().to_owned())),
        }
    }

    /// **Gives the host every permission ask open in `project`** (1.115, #9756).
    pub async fn hold_asks(
        &self,
        project: &str,
        asks: Vec<AskShown>,
    ) -> Result<AsksNowHeld, CallError> {
        let command = Command::HoldAsks {
            project: project.into(),
            asks,
        };
        match self.call(command).await? {
            Answer::AsksHeld(held) => Ok(held),
            other => Err(CallError::Unexpected(other.word().to_owned())),
        }
    }

    /// **Follows the asks the host holds** (1.115, #9756), from `since` where it can.
    pub async fn follow_asks(&self, since: Option<AskCursor>) -> Result<(), CallError> {
        self.done(Command::FollowAsks { since }).await
    }

    /// **Says how the answer the host handed over as `question` ended** (1.115, #9756).
    pub async fn answer_carried(
        &self,
        question: u64,
        outcome: AskOutcome,
    ) -> Result<(), CallError> {
        self.done(Command::AnswerCarried { question, outcome })
            .await
    }

    /// **Says what became of the message the host handed this window** as `question` (1.117,
    /// #9764).
    pub async fn message_delivered(
        &self,
        question: u64,
        outcome: AskOutcome,
    ) -> Result<(), CallError> {
        self.done(Command::MessageDelivered { question, outcome })
            .await
    }

    /// **Says what a paired phone's screens show of `project`** (1.119, #9913).
    pub async fn phone_summary(
        &self,
        project: &str,
        summary: crate::phones::PhoneSummary,
    ) -> Result<(), CallError> {
        self.done(Command::PhoneSummary {
            project: project.to_owned(),
            summary,
        })
        .await
    }

    /// **Answers the phone's read the host handed this window** as `question` (1.119, #9913).
    pub async fn phone_read(
        &self,
        question: u64,
        read: crate::phones::PhoneRead,
    ) -> Result<(), CallError> {
        self.done(Command::PhoneRead { question, read }).await
    }

    /// **Shows the phone that watches `watch` its chat's screen**, as it is now (1.124, #9918).
    pub async fn phone_screen(
        &self,
        watch: u64,
        screen: crate::phones::PhoneScreen,
    ) -> Result<(), CallError> {
        self.done(Command::PhoneScreen { watch, screen }).await
    }

    /// **Sends the phone that follows `follow` what moved** (1.127, #10351): answered once its link
    /// took it, so the next is made then.
    pub async fn phone_conversation(
        &self,
        follow: u64,
        shown: crate::phones::PhoneConversation,
    ) -> Result<(), CallError> {
        self.done(Command::PhoneConversation { follow, shown })
            .await
    }

    /// **Has every phone let go of the conversations it keeps** (1.127, #10351): this window learned
    /// a value to mask.
    pub async fn forget_phone_conversations(&self) -> Result<(), CallError> {
        self.done(Command::ForgetPhoneConversations {}).await
    }

    /// **Says how the phone's mark the host handed this window ended** as `question` (1.120,
    /// #9757).
    pub async fn phone_marked(&self, question: u64, outcome: AskOutcome) -> Result<(), CallError> {
        self.done(Command::PhoneMarked { question, outcome }).await
    }

    /// **Says how the start for a phone the host handed this window ended** as `question` (1.126,
    /// #9914), with the number of the chat it started.
    pub async fn phone_started(
        &self,
        question: u64,
        action: &str,
        outcome: AskOutcome,
        chat: Option<u32>,
    ) -> Result<(), CallError> {
        self.done(Command::PhoneStarted {
            question,
            action: action.to_owned(),
            outcome,
            chat,
        })
        .await
    }

    /// **The phones paired with the host** (1.116, #9758).
    pub async fn phones(&self) -> Result<PhonesNow, CallError> {
        match self.call(Command::Phones).await? {
            Answer::Phones(now) => Ok(*now),
            other => Err(CallError::Unexpected(other.word().to_owned())),
        }
    }

    /// **Takes the phone `device` out of those paired** (1.116, #9758).
    pub async fn remove_phone(&self, device: &str) -> Result<(), CallError> {
        self.done(Command::RemovePhone {
            device: device.into(),
        })
        .await
    }

    /// **Turns the phones' route on or off** (1.116, #9759).
    pub async fn set_route(
        &self,
        on: bool,
        network: Option<String>,
        port: Option<u16>,
    ) -> Result<(), CallError> {
        self.done(Command::SetRoute { on, network, port }).await
    }

    /// **Makes a pairing code** (1.116, #9760).
    pub async fn pair_phone(&self) -> Result<PairingText, CallError> {
        match self.call(Command::PairPhone).await? {
            Answer::PairingCode(code) => Ok(code),
            other => Err(CallError::Unexpected(other.word().to_owned())),
        }
    }

    /// **Pairs the phone that waits, where it shows `number`** (1.116, #9760).
    pub async fn confirm_phone(&self, number: &str) -> Result<(), CallError> {
        self.done(Command::ConfirmPhone {
            number: number.into(),
        })
        .await
    }

    /// **Ends the live code, or the pairing that waits** (1.116, #9760).
    pub async fn cancel_pairing(&self) -> Result<(), CallError> {
        self.done(Command::CancelPairing).await
    }

    /// **Settles the new key `key` that the phone `device` waits with** (1.129).
    pub async fn settle_phone_key(
        &self,
        device: &str,
        key: &str,
        use_it: bool,
    ) -> Result<(), CallError> {
        self.done(Command::SettlePhoneKey {
            device: device.into(),
            key: key.into(),
            use_it,
        })
        .await
    }

    pub async fn stop(&self, chat: &str) -> Result<(), CallError> {
        self.done(Command::Stop { chat: chat.into() }).await
    }

    /// Start a chat, and answer with its id.
    pub async fn start(&self, start: Start) -> Result<String, CallError> {
        match self.call(Command::Start(start)).await? {
            Answer::Started { chat } => Ok(chat),
            other => Err(unexpected(&other)),
        }
    }

    /// Start a hosted program, and answer with its id. A host one version behind refuses it
    /// `unknown_command`; [`Client::start`] is its word for a harness.
    pub async fn start_program(&self, start: StartProgram) -> Result<String, CallError> {
        self.start_program_told(start)
            .await
            .map(|started| started.program)
    }

    /// [`Client::start_program`], answering with all the host said of what it started: its
    /// number and its process too, where it says them (1.2).
    pub async fn start_program_told(
        &self,
        start: StartProgram,
    ) -> Result<ProgramStarted, CallError> {
        match self.call(Command::StartProgram(Box::new(start))).await? {
            Answer::ProgramStarted {
                program,
                number,
                process,
                confined,
                sandbox,
                prompt_key,
                armed_skills,
                skills_not_there,
            } => Ok(ProgramStarted {
                program,
                number,
                process,
                confined: confined.map(|confined| *confined),
                sandbox,
                prompt_key,
                armed_skills: armed_skills.map(|armed| ArmedSkill::bounded(*armed)),
                skills_not_there: skills_not_there.and_then(|not| not.bounded()),
            }),
            other => Err(unexpected(&other)),
        }
    }

    /// Hold `project`, which is at `path` on the host's machine, so programs start in it (1.2).
    pub async fn hold_project(&self, project: &str, path: &str) -> Result<(), CallError> {
        self.done(Command::HoldProject {
            project: project.into(),
            project_path: path.into(),
        })
        .await
    }

    /// Let go of `project` (1.2).
    pub async fn let_go_of_project(&self, project: &str) -> Result<(), CallError> {
        self.done(Command::LetGoOfProject {
            project: project.into(),
        })
        .await
    }

    /// Save `project` from now on, in the host (1.7).
    pub async fn start_saving(&self, project: &str) -> Result<(), CallError> {
        self.done(Command::StartSaving {
            project: project.into(),
        })
        .await
    }

    /// Stop saving `project` in the host (1.7).
    pub async fn stop_saving(&self, project: &str) -> Result<(), CallError> {
        self.done(Command::StopSaving {
            project: project.into(),
        })
        .await
    }

    /// Fetch what came in for `project`, which the host saves (1.7).
    pub async fn fetch_project(&self, project: &str) -> Result<(), CallError> {
        self.done(Command::FetchProject {
            project: project.into(),
        })
        .await
    }

    /// End `program` and forget it (1.2).
    pub async fn close(&self, program: &str) -> Result<(), CallError> {
        self.done(Command::Close {
            program: program.into(),
        })
        .await
    }

    /// Whether `program` is ready to be typed at (1.2).
    pub async fn readiness(&self, program: &str) -> Result<Readiness, CallError> {
        match self
            .call(Command::Readiness {
                program: program.into(),
            })
            .await?
        {
            Answer::Readiness(readiness) => Ok(readiness),
            other => Err(unexpected(&other)),
        }
    }

    /// Deal the next number in `project` (1.3).
    pub async fn deal(&self, project: &str) -> Result<u32, CallError> {
        match self
            .call(Command::Deal {
                project: project.into(),
            })
            .await?
        {
            Answer::Dealt { number } => Ok(number),
            other => Err(unexpected(&other)),
        }
    }

    /// Keeps `note` as the window's note of `program` in the host (1.39, #2025).
    pub async fn note_program(&self, program: &str, note: ProgramNote) -> Result<(), CallError> {
        self.done(Command::NoteProgram {
            program: program.into(),
            note,
        })
        .await
    }

    /// Notes what `program` has started outside its process group so far (1.80, #5806).
    pub async fn note_strays(&self, program: &str) -> Result<(), CallError> {
        self.done(Command::NoteStrays {
            program: program.into(),
        })
        .await
    }

    /// Holds `program` still, or lets it go on (1.85, #6015).
    pub async fn hold(&self, program: &str, still: bool) -> Result<(), CallError> {
        self.done(Command::Hold {
            program: program.into(),
            still,
        })
        .await
    }

    /// Ends `program` as a hibernation, dropping its engine (1.96, #7630).
    pub async fn hibernate(&self, program: &str) -> Result<(), CallError> {
        self.done(Command::Hibernate {
            program: program.into(),
        })
        .await
    }

    /// Every program `project` still has, running or ended, as a window that comes back takes
    /// them back (1.13).
    pub async fn programs_of(&self, project: &str) -> Result<Vec<HeldProgram>, CallError> {
        match self
            .call(Command::ProgramsOf {
                project: project.into(),
            })
            .await?
        {
            Answer::Programs(programs) => Ok(programs),
            other => Err(unexpected(&other)),
        }
    }

    /// Who is open in `project` (1.104, H1.1).
    pub async fn open_chats_of(&self, project: &str) -> Result<Vec<OpenChat>, CallError> {
        match self
            .call(Command::OpenChatsOf {
                project: project.into(),
            })
            .await?
        {
            Answer::OpenChats(chats) => Ok(chats),
            other => Err(unexpected(&other)),
        }
    }

    /// **Who holds the machine's build slots, and who waits** (1.112, #9561).
    pub async fn build_slots(&self) -> Result<BuildSlots, CallError> {
        match self.call(Command::BuildSlots).await? {
            Answer::BuildSlots(slots) => Ok(slots),
            other => Err(unexpected(&other)),
        }
    }

    /// This link is `window`'s (1.22): the confinements of the chats that window started over
    /// the links before, named to this link again.
    pub async fn take_back(&self, window: &str) -> Result<Vec<String>, CallError> {
        match self
            .call(Command::TakeBack {
                window: window.into(),
            })
            .await?
        {
            Answer::TakenBack { confinements } => Ok(confinements),
            other => Err(unexpected(&other)),
        }
    }

    /// The window is quitting: the host ends every program as a quit and stops (1.13).
    pub async fn quit(&self) -> Result<(), CallError> {
        self.done(Command::Quit).await
    }

    /// Asks the host to stop where nobody needs it (1.128, #10478): refused [`IN_USE`] while
    /// anything is in it.
    pub async fn stand_down(&self) -> Result<(), CallError> {
        self.done(Command::StandDown).await
    }

    /// Take this link's desktop out of the runner's peers (1.25, #2525): no later link from it
    /// is admitted. Refused by every host but a runner's, on its link from that desktop.
    pub async fn unpair(&self) -> Result<(), CallError> {
        self.done(Command::Unpair).await
    }

    /// Have the runner keep this link's desktop's profile `profile` (1.43, #2049): whether its
    /// harness says it is signed in there. Refused by every host but a runner's, on its link
    /// from that desktop.
    pub async fn keep_profile(&self, profile: ProfileToKeep) -> Result<ProfileStanding, CallError> {
        match self.call(Command::KeepProfile(profile)).await? {
            Answer::ProfileKept { standing } => Ok(standing),
            other => Err(unexpected(&other)),
        }
    }

    /// Have the runner forget this link's desktop's profile `name` (1.52, #4047), with its
    /// folder and sign-in there. Refused by every host but a runner's, on its link from that
    /// desktop.
    pub async fn forget_profile(&self, name: &str) -> Result<(), CallError> {
        self.done(Command::ForgetProfile {
            name: name.to_owned(),
        })
        .await
    }

    /// Stage `batch` of a profile's settings on this link (1.56, #4081), for a
    /// [`Client::keep_profile`] to keep. Refused by every host but a runner's of 1.56 or later,
    /// on its link from that desktop.
    pub async fn stage_profile_settings(&self, batch: SettingsBatch) -> Result<(), CallError> {
        self.done(Command::StageProfileSettings(batch)).await
    }

    /// A page of the settings files the runner holds of this link's desktop's profile `profile`
    /// (1.61, #4088), and whether more follow. Refused by every host but a runner's of 1.61 or
    /// later, on its link from that desktop.
    pub async fn settings_held(
        &self,
        profile: &str,
        after: Option<String>,
    ) -> Result<(Vec<HeldSetting>, bool), CallError> {
        let asked = Command::SettingsHeld {
            profile: profile.to_owned(),
            after,
        };
        match self.call(asked).await? {
            Answer::SettingsHeld { files, more } => Ok((files, more)),
            other => Err(unexpected(&other)),
        }
    }

    /// The name of each profile the runner keeps for this link's desktop (1.57, #4060). Refused
    /// by every host but a runner's, on its link from that desktop.
    pub async fn kept_profiles(&self) -> Result<Vec<String>, CallError> {
        match self.call(Command::KeptProfiles).await? {
            Answer::Profiles { names } => Ok(names),
            other => Err(unexpected(&other)),
        }
    }

    /// Have the runner hand a login on its loopback the redirect `target` (1.59, #4044): `Ok`
    /// once the login took it. Refused by every host but a runner's, on its link from the
    /// desktop it is paired with.
    pub async fn sign_in_redirect(&self, target: &str) -> Result<(), CallError> {
        match self
            .call(Command::SignInRedirect {
                target: RedirectTarget(target.to_owned()),
            })
            .await?
        {
            Answer::Done => Ok(()),
            other => Err(unexpected(&other)),
        }
    }

    /// **Have the runner start its own sign-in** `start` (1.79): its number on this link.
    pub async fn start_sign_in(&self, start: SignInToStart) -> Result<u32, CallError> {
        match self.call(Command::StartSignIn(start)).await? {
            Answer::SignInStarted { sign_in } => Ok(sign_in),
            other => Err(unexpected(&other)),
        }
    }

    /// **What sign-in `sign_in` printed since it was last asked** (1.79): on its output, on its
    /// error output, and how it ended once all it printed was read.
    pub async fn sign_in_next(
        &self,
        sign_in: u32,
    ) -> Result<(Vec<u8>, Vec<u8>, Option<SignInEnded>), CallError> {
        match self.call(Command::SignInNext { sign_in }).await? {
            Answer::SignInPrinted { out, err, ended } => Ok((out, err, ended)),
            other => Err(unexpected(&other)),
        }
    }

    /// **Types `bytes` to sign-in `sign_in`** (1.79).
    pub async fn sign_in_input(&self, sign_in: u32, bytes: Vec<u8>) -> Result<(), CallError> {
        match self.call(Command::SignInInput { sign_in, bytes }).await? {
            Answer::Done => Ok(()),
            other => Err(unexpected(&other)),
        }
    }

    /// **Ends sign-in `sign_in`** (1.79).
    pub async fn end_sign_in(&self, sign_in: u32) -> Result<(), CallError> {
        match self.call(Command::EndSignIn { sign_in }).await? {
            Answer::Done => Ok(()),
            other => Err(unexpected(&other)),
        }
    }

    /// Ask the desktop's host to relay this link to the runner it keeps as `runner` (1.33,
    /// #2679): the link's first command, before [`Client::subscribe`]. Answers the runner it
    /// reached, as `<pool>/<runner>` (1.48, #3417), or `None` from a host before 1.48.
    pub async fn relay_to(&self, runner: &str) -> Result<Option<String>, CallError> {
        match self
            .call(Command::RelayTo {
                runner: runner.to_owned(),
            })
            .await?
        {
            Answer::Done => Ok(None),
            Answer::RelayedTo { runner } => Ok(Some(runner)),
            other => Err(unexpected(&other)),
        }
    }

    /// Have the host take into `repo` of `project` the refs `refs` names (1.34, #2046), from the
    /// bundle this client writes on the code stream the host opens for `transfer`, which the
    /// client takes from its streams ([`crate::view::Viewer::accept_any`]), checking out
    /// `checkout` in a repository that has nothing checked out yet. Answers every branch and
    /// snapshot the repository holds after it.
    pub async fn take_code(
        &self,
        project: &str,
        repo: &str,
        transfer: u64,
        refs: Vec<CodeRef>,
        checkout: Option<String>,
    ) -> Result<Vec<CodeRef>, CallError> {
        self.code(Command::TakeCode {
            project: project.to_owned(),
            repo: repo.to_owned(),
            transfer,
            refs,
            checkout,
            moving: false,
            held: None,
            waits: false,
            shallow: Vec::new(),
        })
        .await
    }

    /// [`Client::take_code`], the send held to what `held` gives it (1.65, spec #4275).
    pub async fn take_code_held(
        &self,
        project: &str,
        repo: &str,
        transfer: u64,
        refs: Vec<CodeRef>,
        checkout: Option<String>,
        held: Option<CodeHeld>,
    ) -> Result<Vec<CodeRef>, CallError> {
        self.code(Command::TakeCode {
            project: project.to_owned(),
            repo: repo.to_owned(),
            transfer,
            refs,
            checkout,
            moving: false,
            held,
            waits: false,
            shallow: Vec::new(),
        })
        .await
    }

    /// [`Client::take_code_held`], naming `shallow`, the commits the bundle carries without their
    /// parents, for the host to record first (1.118, #9929).
    #[allow(clippy::too_many_arguments)]
    pub async fn take_code_cut(
        &self,
        project: &str,
        repo: &str,
        transfer: u64,
        refs: Vec<CodeRef>,
        checkout: Option<String>,
        held: Option<CodeHeld>,
        shallow: Vec<String>,
    ) -> Result<Vec<CodeRef>, CallError> {
        self.code(Command::TakeCode {
            project: project.to_owned(),
            repo: repo.to_owned(),
            transfer,
            refs,
            checkout,
            moving: false,
            held,
            waits: false,
            shallow,
        })
        .await
    }

    /// [`Client::take_code`], taking the repository's work tree over onto `checkout` and its
    /// snapshot as a chat moves to the host (1.44, #2048).
    pub async fn take_work(
        &self,
        project: &str,
        repo: &str,
        transfer: u64,
        refs: Vec<CodeRef>,
        checkout: String,
    ) -> Result<Vec<CodeRef>, CallError> {
        self.code(Command::TakeCode {
            project: project.to_owned(),
            repo: repo.to_owned(),
            transfer,
            refs,
            checkout: Some(checkout),
            moving: true,
            held: None,
            waits: false,
            shallow: Vec::new(),
        })
        .await
    }

    /// [`Client::take_work`], the send held to what `held` gives it (1.65, spec #4275).
    pub async fn take_work_held(
        &self,
        project: &str,
        repo: &str,
        transfer: u64,
        refs: Vec<CodeRef>,
        checkout: String,
        held: Option<CodeHeld>,
    ) -> Result<Vec<CodeRef>, CallError> {
        self.code(Command::TakeCode {
            project: project.to_owned(),
            repo: repo.to_owned(),
            transfer,
            refs,
            checkout: Some(checkout),
            moving: true,
            held,
            waits: false,
            shallow: Vec::new(),
        })
        .await
    }

    /// [`Client::give_code`], with the work tree's uncommitted work as its branch's snapshot, as
    /// a chat moves off the host (1.44, #2048).
    pub async fn give_work(
        &self,
        project: &str,
        repo: &str,
        transfer: u64,
        have: Vec<String>,
    ) -> Result<Vec<CodeRef>, CallError> {
        self.code(Command::GiveCode {
            project: project.to_owned(),
            repo: repo.to_owned(),
            transfer,
            have,
            with_work: true,
            with_turns: false,
        })
        .await
    }

    /// Have the host keep chat's conversation `conversation`, written on the code stream it
    /// opens for `transfer`, as `file` in the harness folder of `profile` there, for a chat in
    /// `workspace` of `project` (1.44, #2048).
    pub async fn take_conversation(
        &self,
        project: &str,
        transfer: u64,
        workspace: &str,
        profile: &str,
        conversation: &str,
        file: &str,
    ) -> Result<(), CallError> {
        self.done(Command::TakeConversation {
            project: project.to_owned(),
            transfer,
            workspace: workspace.to_owned(),
            profile: profile.to_owned(),
            conversation: conversation.to_owned(),
            file: file.to_owned(),
        })
        .await
    }

    /// Have the host write chat's conversation `conversation` of `profile` on the code stream
    /// it opens for `transfer` (1.44, #2048). Answers where the harness keeps it.
    pub async fn give_conversation(
        &self,
        project: &str,
        transfer: u64,
        workspace: &str,
        profile: &str,
        conversation: &str,
    ) -> Result<String, CallError> {
        match self
            .call(Command::GiveConversation {
                project: project.to_owned(),
                transfer,
                workspace: workspace.to_owned(),
                profile: profile.to_owned(),
                conversation: conversation.to_owned(),
            })
            .await?
        {
            Answer::Conversation { file } => Ok(file),
            other => Err(unexpected(&other)),
        }
    }

    /// **The branches and snapshots the host holds of `repo` in `project`** (1.100, #7866): none
    /// where it holds no such repository yet.
    /// And what it can do with code (1.109, #9345).
    pub async fn heads_held(&self, project: &str, repo: &str) -> Result<HeadsHeld, CallError> {
        match self
            .call(Command::HeadsHeld {
                project: project.to_owned(),
                repo: repo.to_owned(),
                waits: false,
            })
            .await?
        {
            Answer::Code { heads, abilities } => Ok(HeadsHeld { heads, abilities }),
            other => Err(unexpected(&other)),
        }
    }

    /// **Say that the work of a branch folder of `project` is fetched** (1.141, #10328), so the
    /// host may let it go. Answers what became of it.
    pub async fn let_folder_go(
        &self,
        project: &str,
        fetched: FetchedFolder,
    ) -> Result<FolderCameTo, CallError> {
        match self
            .call(Command::LetFolderGo {
                project: project.to_owned(),
                fetched,
            })
            .await?
        {
            Answer::FolderLetGo { came_to } => Ok(came_to),
            other => Err(unexpected(&other)),
        }
    }

    /// **Fetch from a forge into the runner's quarantine, then into a clone** (1.113, #9362):
    /// `fetch` is a [`Command::FetchForge`]. Answers the wants the clone holds after it.
    pub async fn fetch_forge(&self, fetch: Command) -> Result<Vec<ForgeWant>, CallError> {
        debug_assert!(matches!(fetch, Command::FetchForge { .. }));
        match self.call(fetch).await? {
            Answer::ForgeFetched { held } => Ok(held),
            other => Err(unexpected(&other)),
        }
    }

    /// **How much the host holds of the send `send_id`** (1.114, #9353): that many bytes, and
    /// their SHA-256.
    pub async fn code_resume(&self, send_id: SendId) -> Result<(u64, BundleSha256), CallError> {
        match self.call(Command::CodeResume { send_id }).await? {
            Answer::Resume { bytes_held, sha256 } => Ok((bytes_held, sha256)),
            other => Err(unexpected(&other)),
        }
    }

    /// **Let go of the send `send_id`** (1.113, #9362; 1.114, #9353): its forge fetch ends, and
    /// what the host holds of it goes. Nothing where there is neither.
    pub async fn code_drop(&self, send_id: SendId) -> Result<(), CallError> {
        match self.call(Command::CodeDrop { send_id }).await? {
            Answer::Done => Ok(()),
            other => Err(unexpected(&other)),
        }
    }

    /// **The clones the host holds in `workspace`** of `project` (1.51, #3811), by their folder
    /// names, and the `origin` URL the host names for each it can (1.54, #3985).
    pub async fn clones_of(
        &self,
        project: &str,
        workspace: &str,
    ) -> Result<(Vec<String>, BTreeMap<String, String>), CallError> {
        match self
            .call(Command::ClonesOf {
                project: project.to_owned(),
                workspace: workspace.to_owned(),
            })
            .await?
        {
            Answer::Clones { repos, origins } => Ok((repos, origins)),
            other => Err(unexpected(&other)),
        }
    }

    /// **A file chat `program` printed, as its host finds it** (1.93, #6387): only looked at,
    /// with no `at`; its bytes from `at` otherwise.
    pub async fn read_file(
        &self,
        program: &str,
        path: &str,
        reach: FileReach,
        at: Option<u64>,
    ) -> Result<FileRead, CallError> {
        match self
            .call(Command::ReadFile {
                program: program.to_owned(),
                path: path.to_owned(),
                reach,
                at,
            })
            .await?
        {
            Answer::File(read) => Ok(*read),
            other => Err(unexpected(&other)),
        }
    }

    /// **Every repository in the projects the host keeps** (1.69, #4569), and what it could not
    /// look through.
    pub async fn repos_held(&self) -> Result<(Vec<RepoHeld>, Vec<String>), CallError> {
        match self.call(Command::ReposHeld).await? {
            Answer::ReposHeld { repos, unread } => Ok((repos, unread)),
            other => Err(unexpected(&other)),
        }
    }

    /// **How full the host's disk is, and what holds it** (1.142, #10756), measured anew where
    /// `measure` says so and it was not lately.
    pub async fn disk_held(&self, measure: bool) -> Result<DiskHeld, CallError> {
        match self.call(Command::DiskHeld { measure }).await? {
            Answer::DiskHeld(said) => Ok(said),
            other => Err(unexpected(&other)),
        }
    }

    /// Have the host write a bundle of `repo`'s branches in `project` on the code stream it
    /// opens for `transfer` (1.34, #2046), leaving out what `have` reaches. Answers the branches
    /// the bundle is of.
    pub async fn give_code(
        &self,
        project: &str,
        repo: &str,
        transfer: u64,
        have: Vec<String>,
    ) -> Result<Vec<CodeRef>, CallError> {
        self.code(Command::GiveCode {
            project: project.to_owned(),
            repo: repo.to_owned(),
            transfer,
            have,
            with_work: false,
            with_turns: false,
        })
        .await
    }

    /// [`Client::give_code`], with the repository's turns among the refs answered (1.78,
    /// #5427): only of a host of [`KNOWS_TURNS`] or later.
    pub async fn give_code_with_turns(
        &self,
        project: &str,
        repo: &str,
        transfer: u64,
        have: Vec<String>,
    ) -> Result<Vec<CodeRef>, CallError> {
        self.code(Command::GiveCode {
            project: project.to_owned(),
            repo: repo.to_owned(),
            transfer,
            have,
            with_work: false,
            with_turns: true,
        })
        .await
    }

    /// **Have the host undo turn `number` of chat `chat`** in `workspace`'s clone `repo` of
    /// `project`, its branch folder `piece` where one is named (1.78, #5427).
    #[allow(clippy::too_many_arguments)]
    pub async fn undo_turn(
        &self,
        project: &str,
        workspace: &str,
        repo: &str,
        piece: Option<&str>,
        chat: &str,
        number: u32,
    ) -> Result<Answer, CallError> {
        match self
            .call(Command::UndoTurn {
                project: project.to_owned(),
                workspace: workspace.to_owned(),
                repo: repo.to_owned(),
                piece: piece.map(str::to_owned),
                chat: chat.to_owned(),
                number,
            })
            .await?
        {
            answer @ (Answer::TurnUndone { .. } | Answer::UndoWaits { .. }) => Ok(answer),
            other => Err(unexpected(&other)),
        }
    }

    async fn code(&self, command: Command) -> Result<Vec<CodeRef>, CallError> {
        match self.call(command).await? {
            Answer::Code { heads, .. } => Ok(heads),
            other => Err(unexpected(&other)),
        }
    }

    /// Cancel the engine's download for browser `program`'s start (1.37, #2207): nothing of it
    /// is kept.
    pub async fn cancel_engine_download(&self, program: &str) -> Result<(), CallError> {
        self.done(Command::CancelEngineDownload {
            program: program.to_owned(),
        })
        .await
    }

    /// Throw the kill switch: every program the host runs ends, and none starts until the
    /// window re-arms (1.5).
    pub async fn stop_all(&self) -> Result<KillSwitch, CallError> {
        self.kill_switch_after(Command::StopAll).await
    }

    /// Let programs start again (1.5): refused on every link but the window's.
    pub async fn rearm(&self) -> Result<KillSwitch, CallError> {
        self.kill_switch_after(Command::Rearm).await
    }

    /// **Asks the host for a grade, as a terminal** (1.63, SK-61): what the window answered.
    pub async fn ask_grade(
        &self,
        project: &str,
        project_path: &str,
        ask: GradeAsk,
    ) -> Result<GradeAnswer, CallError> {
        match self
            .call(Command::AskGrade {
                project: project.to_owned(),
                project_path: project_path.to_owned(),
                ask,
            })
            .await?
        {
            Answer::GradeAnswered(answer) => Ok(answer),
            other => Err(CallError::Unexpected(other.word().to_owned())),
        }
    }

    /// **Asks the host to audit a skill change made at this terminal** (1.82, SK-11a): answered
    /// once the host has made it durable, or refused in its words.
    pub async fn audit_skill_change(
        &self,
        project_path: &str,
        change: SkillChangeAudit,
    ) -> Result<(), CallError> {
        match self
            .call(Command::AuditSkillChange {
                project_path: project_path.to_owned(),
                change,
            })
            .await?
        {
            Answer::Done => Ok(()),
            other => Err(unexpected(&other)),
        }
    }

    /// **Where the host's own event log ends now** (1.41, #3393): its device, and the `seq` of
    /// its last line.
    pub async fn log_end(&self) -> Result<(String, u64), CallError> {
        match self.call(Command::LogEnd).await? {
            Answer::LogEnd { device, seq } => Ok((device, seq)),
            other => Err(unexpected(&other)),
        }
    }

    /// Whether every agent is stopped (1.5).
    pub async fn kill_switch(&self) -> Result<KillSwitch, CallError> {
        self.kill_switch_after(Command::KillSwitch).await
    }

    async fn kill_switch_after(&self, command: Command) -> Result<KillSwitch, CallError> {
        match self.call(command).await? {
            Answer::KillSwitch(switch) => Ok(switch),
            other => Err(unexpected(&other)),
        }
    }

    /// Send `command` now, behind every command sent before it on this client, and answer with
    /// a future of its answer: what keeps the order of commands sent from one thread without
    /// waiting for each answer (a host keeps the order of those of one lane).
    pub fn call_now(
        &self,
        command: Command,
    ) -> impl Future<Output = Result<Answer, CallError>> + Send + 'static {
        let (reply, answer) = oneshot::channel();
        let sent = self.asks.send(Ask::Session(command, reply));
        async move {
            sent.map_err(|_| CallError::Closed("the link is closed".into()))?;
            answer
                .await
                .map_err(|_| CallError::Closed("the link is closed".into()))?
        }
    }

    /// Attach a view of `kind` on `program`: its stream comes on the [`Acceptor`]
    /// [`Client::new`] gave. A host one version behind refuses it `unknown_command`;
    /// [`Client::attach`] is its word for a terminal view.
    pub async fn attach_view(&self, program: &str, kind: ViewKind) -> Result<Attached, CallError> {
        let attach = Command::AttachView {
            program: program.into(),
            kind,
            role: None,
            rate: None,
            history: None,
        };
        match self.call(attach).await? {
            Answer::Attached(attached) => Ok(attached),
            other => Err(unexpected(&other)),
        }
    }

    /// Attach a browser view of `program` as `role`, at most `rate` frames a second when given
    /// (1.6): its stream of whole frames comes on the [`Acceptor`] [`Client::new`] gave.
    pub async fn attach_browser_view(
        &self,
        program: &str,
        role: ViewRole,
        rate: Option<u32>,
    ) -> Result<Attached, CallError> {
        let attach = Command::AttachView {
            program: program.into(),
            kind: ViewKind::Browser,
            role: Some(role),
            rate,
            history: None,
        };
        match self.call(attach).await? {
            Answer::Attached(attached) => Ok(attached),
            other => Err(unexpected(&other)),
        }
    }

    /// One act of browser `program`'s, under the act's own id `call_id` (1.11): what the browser
    /// answered, or its driver's refusal ([`BROWSER_REFUSED`]).
    pub async fn browse(
        &self,
        program: &str,
        call_id: &str,
        act: crate::browsing::Act,
    ) -> Result<crate::browsing::Browsed, CallError> {
        match self
            .call(Command::Browse {
                program: program.into(),
                call_id: call_id.into(),
                act,
                reach: None,
            })
            .await?
        {
            Answer::Browsed(browsed) => Ok(*browsed),
            other => Err(unexpected(&other)),
        }
    }

    /// purlis performs `login` in browser `program` (1.18, #2016): the page it left once it
    /// handed the browser back, or why the login did not go through ([`BROWSER_REFUSED`]).
    pub async fn log_in(
        &self,
        program: &str,
        login: crate::browsing::LogIn,
    ) -> Result<crate::browsing::Browsed, CallError> {
        match self
            .call(Command::LogIn {
                program: program.into(),
                login: Box::new(login),
            })
            .await?
        {
            Answer::Browsed(browsed) => Ok(*browsed),
            other => Err(unexpected(&other)),
        }
    }

    /// purlis puts `fill`'s value into its field in browser `program` (1.72, #5115): the page as
    /// it is now, or why nothing was filled ([`BROWSER_REFUSED`]).
    pub async fn fill_secret(
        &self,
        program: &str,
        fill: crate::browsing::FillSecret,
    ) -> Result<crate::browsing::Browsed, CallError> {
        match self
            .call(Command::FillSecret {
                program: program.into(),
                fill: Box::new(fill),
            })
            .await?
        {
            Answer::Browsed(browsed) => Ok(*browsed),
            other => Err(unexpected(&other)),
        }
    }

    /// The person takes browser `program` over (1.14): who drives it now.
    pub async fn take_over(&self, program: &str) -> Result<crate::browsing::Driver, CallError> {
        self.driving(Command::TakeOver {
            program: program.into(),
        })
        .await
    }

    /// The person hands browser `program` back (1.14): who drives it now.
    pub async fn hand_back(&self, program: &str) -> Result<crate::browsing::Driver, CallError> {
        self.driving(Command::HandBack {
            program: program.into(),
        })
        .await
    }

    async fn driving(&self, command: Command) -> Result<crate::browsing::Driver, CallError> {
        match self.call(command).await? {
            Answer::Driving { driver } => Ok(driver),
            other => Err(unexpected(&other)),
        }
    }

    /// One event of the person's in browser `program`, which they drive (1.14).
    pub async fn browser_input(
        &self,
        program: &str,
        input: crate::browsing::Input,
    ) -> Result<(), CallError> {
        self.done(Command::BrowserInput {
            program: program.into(),
            input,
        })
        .await
    }

    /// The person sets the size of browser `program`'s pages, in CSS pixels (1.14).
    pub async fn size_browser(
        &self,
        program: &str,
        width: u16,
        height: u16,
    ) -> Result<(), CallError> {
        self.done(Command::SizeBrowser {
            program: program.into(),
            width,
            height,
        })
        .await
    }

    /// The person opens the DevTools of the page browser `program` shows, `width` by `height`
    /// (1.45, #2028), or sizes them where they are open.
    pub async fn inspect(&self, program: &str, width: u16, height: u16) -> Result<(), CallError> {
        self.done(Command::Inspect {
            program: program.into(),
            width,
            height,
        })
        .await
    }

    /// One event of the person's into browser `program`'s open DevTools (1.45).
    pub async fn inspector_input(
        &self,
        program: &str,
        input: crate::browsing::Input,
    ) -> Result<(), CallError> {
        self.done(Command::InspectorInput {
            program: program.into(),
            input,
        })
        .await
    }

    /// Attach a view of terminal `program` whose snapshots draw at most `history` lines of its
    /// history, the newest (1.71, #4742): its stream comes on the [`Acceptor`] [`Client::new`]
    /// gave, and the answer's `older` says how many lines are kept above them. A host before
    /// 1.71 draws all of them, and answers no `older`.
    pub async fn attach_terminal_view_within(
        &self,
        program: &str,
        history: u32,
    ) -> Result<Attached, CallError> {
        let attach = Command::AttachView {
            program: program.into(),
            kind: ViewKind::Terminal,
            role: None,
            rate: None,
            history: Some(history),
        };
        match self.call(attach).await? {
            Answer::Attached(attached) => Ok(attached),
            other => Err(unexpected(&other)),
        }
    }

    /// Attach a view of browser `program`'s open DevTools (1.45): its stream of whole frames
    /// comes on the [`Acceptor`] [`Client::new`] gave.
    pub async fn attach_inspector_view(&self, program: &str) -> Result<Attached, CallError> {
        let attach = Command::AttachView {
            program: program.into(),
            kind: ViewKind::Inspector,
            role: Some(ViewRole::Focused),
            rate: None,
            history: None,
        };
        match self.call(attach).await? {
            Answer::Attached(attached) => Ok(attached),
            other => Err(unexpected(&other)),
        }
    }

    /// Close a view this client attached. The program keeps running.
    pub async fn detach_view(&self, program: &str, view: u32) -> Result<(), CallError> {
        self.done(Command::DetachView {
            program: program.into(),
            view,
        })
        .await
    }

    /// Subscribe from `since`: the events come on the [`Events`] [`Client::new`] gave. A
    /// reader that leaves too many unread is told so there ([`Told::FellBehind`]), and
    /// subscribes again from the cursor it is given.
    pub async fn subscribe(&self, since: Since) -> Result<(), CallError> {
        match self.call(Command::Subscribe { since }).await? {
            Answer::Subscribed => Ok(()),
            other => Err(unexpected(&other)),
        }
    }

    pub async fn unsubscribe(&self) -> Result<(), CallError> {
        self.done(Command::Unsubscribe).await
    }

    /// Open the UI RPC beside the session protocol, as one build of the app: the host serves
    /// it only to `local-ui`, and only to its own build ([`crate::ui`]).
    pub async fn ui(&self, build: &str) -> Result<ui::Client, CallError> {
        ui::Client::open(self.asks.clone(), build).await
    }

    async fn done(&self, command: Command) -> Result<(), CallError> {
        match self.call(command).await? {
            Answer::Done => Ok(()),
            other => Err(unexpected(&other)),
        }
    }
}

fn unexpected(answer: &Answer) -> CallError {
    CallError::Unexpected(serde_json::to_string(answer).unwrap_or_default())
}

/// The client's side of its subscription: the bounded queue its reader reads, and where the
/// reader would read on from.
struct Subscribed {
    queue: mpsc::Sender<Told>,
    /// Whether the host's pushes are being kept: from a `subscribe` the host answered until
    /// the reader falls behind.
    live: bool,
    /// For each device, the last `seq` queued, or the one subscribed from.
    cursor: Since,
    /// The cursor of each `subscribe` not yet answered, by its call's number.
    asked: HashMap<u64, Since>,
}

impl Subscribed {
    /// A queue of `most` events (one at the least), and one place more: the last place is
    /// kept for the word that the reader fell behind, so that word always fits, in its order.
    fn queue(most: usize) -> (Subscribed, Events) {
        let (queue, events) = mpsc::channel(most.max(1).saturating_add(1));
        let subscribed = Subscribed {
            queue,
            live: false,
            cursor: Since::new(),
            asked: HashMap::new(),
        };
        (subscribed, events)
    }

    /// The host answered the call numbered `re`: when that is a `subscribe` it accepted, its
    /// events are kept from here on, and the cursor is the one it was made from.
    fn answered(&mut self, re: u64, accepted: bool) {
        if let Some(since) = self.asked.remove(&re)
            && accepted
        {
            self.cursor = since;
            self.live = true;
        }
    }

    /// Queue what the host pushed. Answers `true` when the reader has just fallen behind, and
    /// the host is to be told to stop: the queue has only its last place left, which takes the
    /// word of it. What comes after that is not kept, and is asked for again from the cursor.
    fn pushed(&mut self, pushed: Pushed) -> bool {
        // A view's end is the link's own word, not an event: it is kept whether or not the
        // client subscribed, while the queue has room for it beside the word it may need.
        if let Pushed::ViewEnded { .. } = pushed {
            if self.queue.capacity() > 1 {
                let _ = self.queue.try_send(Told::Pushed(pushed));
            }
            return false;
        }
        if !self.live {
            return false;
        }
        if self.queue.capacity() > 1 {
            match &pushed {
                Pushed::Event(event) => {
                    self.cursor.insert(event.device_id.clone(), event.seq);
                }
                // The gap is told by this very frame: reading on from before it would only
                // tell it again.
                Pushed::Missed {
                    device, resumes_at, ..
                } => {
                    self.cursor
                        .insert(device.clone(), resumes_at.saturating_sub(1));
                }
                // None is an event of the log: the cursor stays where it is.
                Pushed::Ended { .. }
                | Pushed::ViewEnded { .. }
                | Pushed::Heard { .. }
                | Pushed::Sandbox { .. }
                | Pushed::Saving { .. }
                | Pushed::WhoIsMidTurn { .. }
                | Pushed::HomeMoved { .. }
                | Pushed::LinkDown { .. }
                | Pushed::LinkBack {}
                | Pushed::NotHeld { .. }
                | Pushed::EngineDownload { .. }
                | Pushed::CodeFetchProgress { .. }
                | Pushed::MakingRoom { .. }
                | Pushed::GradeAsked { .. }
                | Pushed::StopGrade { .. }
                | Pushed::GradeStep { .. }
                // The asks have a cursor of their own, which their client keeps (1.115).
                | Pushed::Asks(_)
                | Pushed::AskChanged(_)
                | Pushed::CarryAnswer(_)
                | Pushed::DeliverMessage(_)
                | Pushed::ReadForAPhone(_)
                | Pushed::WatchForAPhone(_)
                | Pushed::UnwatchForAPhone { .. }
                | Pushed::FollowForAPhone(_)
                | Pushed::UnfollowForAPhone { .. }
                | Pushed::MarkForAPhone(_)
                | Pushed::StartForAPhone(_)
                | Pushed::PhonesChanged {}
                | Pushed::AtAPhone { .. } => {}
            };
            let _ = self.queue.try_send(Told::Pushed(pushed));
            return false;
        }
        self.live = false;
        // With no place left at all, the last thing queued is the word from the time before,
        // nothing has been read or kept since, and its cursor is still where to read on from.
        let _ = self.queue.try_send(Told::FellBehind {
            since: self.cursor.clone(),
        });
        true
    }
}

/// The client's driver: it numbers each call, sends it, and hands each answer to whoever
/// waits for it, and each pushed event to [`Events`], which it holds to a bound.
async fn drive(mut link: Link, mut asked: mpsc::UnboundedReceiver<Ask>, mut pushed: Subscribed) {
    let mut next_id: u64 = 1;
    let mut waiting: HashMap<u64, oneshot::Sender<Result<Answer, CallError>>> = HashMap::new();
    let mut ui = ui::Waiting::default();
    let why = loop {
        let next = tokio::select! {
            ask = asked.recv() => Driven::Ask(ask),
            frame = link.control().next() => Driven::Frame(frame),
        };
        match next {
            // Every handle is gone, so nobody is left to answer; or a holder ended the link.
            Driven::Ask(None) | Driven::Ask(Some(Ask::End)) => return,
            Driven::Ask(Some(ask)) => {
                let id = next_id;
                next_id += 1;
                let frame = match ask {
                    Ask::Session(command, reply) => {
                        if let Command::Subscribe { since } = &command {
                            pushed.asked.insert(id, since.clone());
                        }
                        waiting.insert(id, reply);
                        Frame::Call(Call { id, command })
                    }
                    Ask::Ui(ask) => Frame::Ui(ui.ask(id, ask)),
                    Ask::End => unreachable!("matched above"),
                };
                if let Err(e) = link.control().send(frame.to_bytes()).await {
                    break e.to_string();
                }
            }
            Driven::Frame(None) => break "the host closed the link".to_owned(),
            Driven::Frame(Some(Err(e))) => break e.to_string(),
            Driven::Frame(Some(Ok(frame))) => match serde_json::from_slice::<Frame>(&frame) {
                Ok(Frame::Reply(Reply { re, outcome })) => {
                    pushed.answered(re, outcome == Outcome::Ok(Answer::Subscribed));
                    if let Some(reply) = waiting.remove(&re) {
                        let _ = reply.send(match outcome {
                            Outcome::Ok(answer) => Ok(answer),
                            Outcome::Refused(refusal) => Err(CallError::Refused(refusal)),
                        });
                    }
                }
                Ok(Frame::Pushed(event)) => {
                    if pushed.pushed(event) {
                        // The reader fell behind: the host is told to stop pushing, in a call
                        // of the driver's own, whose answer nobody waits for. It is sent
                        // before any call made on reading that word, so a subscription made
                        // again on it comes after.
                        let id = next_id;
                        next_id += 1;
                        let stop = Frame::Call(Call {
                            id,
                            command: Command::Unsubscribe,
                        });
                        if let Err(e) = link.control().send(stop.to_bytes()).await {
                            break e.to_string();
                        }
                    }
                }
                Ok(Frame::Ui(frame)) => ui.answered(frame),
                // A reply this client cannot read fails its call, rather than leaving it to
                // wait for an answer that has come.
                Err(e) => {
                    if let Some(re) = unreadable_reply(&frame) {
                        pushed.answered(re, false);
                        if let Some(reply) = waiting.remove(&re) {
                            let _ = reply.send(Err(CallError::Unexpected(format!(
                                "a reply this client cannot read ({e})"
                            ))));
                        }
                    }
                }
                // A call from the host: not this client's to answer.
                Ok(Frame::Call(_)) => {}
            },
        }
    };
    for (_, reply) in waiting.drain() {
        let _ = reply.send(Err(CallError::Closed(why.clone())));
    }
    ui.closed(&why);
}

/// The number of the call a frame that did not read as a frame answers, if it is a reply.
fn unreadable_reply(frame: &[u8]) -> Option<u64> {
    let value: serde_json::Value = serde_json::from_slice(frame).ok()?;
    value.get("reply")?.get("re")?.as_u64()
}

// Held for one turn of the loop that reads it, on its stack: nothing keeps one.
#[allow(clippy::large_enum_variant)]
enum Driven {
    Ask(Option<Ask>),
    Frame(Option<Result<Bytes, LinkError>>),
}

/// Bytes as standard base64 in JSON, so a keystroke that is not UTF-8 crosses whole.
mod base64_bytes {
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(bytes: &[u8], to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&STANDARD.encode(bytes))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<u8>, D::Error> {
        let text = String::deserialize(from)?;
        STANDARD.decode(text).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod start_policy_tests {
    use super::*;

    fn launch(set: &[(&str, &str)]) -> Launch {
        serde_json::from_value(serde_json::json!({
            "program": "claude",
            "set": set,
        }))
        .expect("a launch")
    }

    #[test]
    fn a_launchs_start_policy_is_the_last_it_sets_and_none_where_it_sets_none() {
        assert_eq!(start_policy_of(&launch(&[("HOME", "/h")])), None);
        assert_eq!(
            start_policy_of(&launch(&[
                (START_POLICY_ENV, "guards.git=log"),
                ("HOME", "/h"),
                (START_POLICY_ENV, "guards.git=enforce"),
            ])),
            Some("guards.git=enforce".to_owned())
        );
    }

    #[test]
    fn a_held_program_from_a_host_before_1_105_has_no_start_policy() {
        let older = serde_json::json!({
            "program": "p", "kind": "harness", "number": 1, "cols": 80, "rows": 24,
        });
        let held: HeldProgram = serde_json::from_value(older).expect("an older answer reads");
        assert_eq!(held.start_policy, None);
        let wire = serde_json::to_value(&held).expect("written");
        assert!(!wire.to_string().contains("start_policy"), "{wire}");
    }
}
