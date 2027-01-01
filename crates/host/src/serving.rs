// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The host's socket, its lock and its credentials, and the session protocol on each link it
//! admits ([`serve`]; the steps are the crate's docs).

use std::fs::{File, TryLockError};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use purlis_session_protocol::auth::{Credentials, Scope};
use purlis_session_protocol::hostlink::{self, Handshake, Identity, Liveness, Pinned};
use purlis_session_protocol::link;
use purlis_session_protocol::local::Listener;
use purlis_session_protocol::session;

use crate::hosting::Hosting;
use crate::say;
use crate::signingin::SignIns;
pub use crate::signingin::SigningIn;

/// Where a host listens and keeps what it mints: its socket, the lock beside it, and the folder
/// of its scopes' credentials. The window and `purlis serve` name the same place
/// (`purlis_core::hostsocket`, `purlis_core::machine::charterd`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub socket: PathBuf,
    pub lock: PathBuf,
    pub credentials: PathBuf,
}

impl Place {
    /// The place of a host whose socket is `socket` and whose credentials are in
    /// `credentials`: its lock is beside the socket, named as it is with `.lock` for `.sock`
    /// ([`LOCK`] beside `purlisd.sock`), so the host of another config home, whose socket has a
    /// name of its own in the same folder (#2114), holds a lock of its own.
    pub fn at(socket: PathBuf, credentials: PathBuf) -> Place {
        Place {
            lock: socket.with_extension("lock"),
            socket,
            credentials,
        }
    }

    /// Where a runner's host takes links from its desktop (ADR 0078 §2: the bridge a
    /// connector runs opens it): beside its socket, named as it is with `.link.sock` for
    /// `.sock`, in the same folder that is this user's alone.
    pub fn link(&self) -> PathBuf {
        self.socket.with_extension("link.sock")
    }
}

/// Who a runner's host is on a link and the one desktop it admits (ADR 0078 §3, ruled
/// 2026-10-15), read as each link arrives: `Ok(None)` while it is not paired, which admits no
/// link, and an `Err` when what it keeps cannot be read safely, which admits none either.
pub type Answering = Arc<dyn Fn() -> Result<Option<(Identity, Pinned)>, String> + Send + Sync>;

/// Takes the desktop a link proved out of a runner's peers, as that desktop removes the runner
/// (`unpair`, 1.25, #2525): no later link from it is admitted.
pub type Unpairing = Arc<dyn Fn(&Pinned) -> Result<(), String> + Send + Sync>;

/// Keeps a profile for the desktop a link proved, on the runner (`keep_profile`, 1.43, #2049),
/// and says whether its harness says it is signed in there. The profile is handed over whole, so
/// its settings are held once (#4396).
pub type Keeping = Arc<
    dyn Fn(&Pinned, session::ProfileToKeep) -> Result<session::ProfileStanding, String>
        + Send
        + Sync,
>;

/// Forgets the profile of a name the runner keeps for the desktop a link proved, with its
/// folder and sign-in there (`forget_profile`, 1.52, #4047).
pub type Forgetting = Arc<dyn Fn(&Pinned, &str) -> Result<(), String> + Send + Sync>;

/// The harness whose own folders forgetting the named profile would delete, for the desktop a
/// link proved: that desktop's adopted folder, kept here as the harness's default (#4142). None
/// for any other profile.
pub type DeletingOwnFolders =
    Arc<dyn Fn(&Pinned, &str) -> Result<Option<String>, String> + Send + Sync>;

/// The name of each profile the runner keeps for the desktop a link proved, and for no other
/// (`kept_profiles`, 1.57, #4060).
pub type Listing = Arc<dyn Fn(&Pinned) -> Result<Vec<String>, String> + Send + Sync>;

/// A page of the settings files the runner holds of the profile named, for the desktop a link
/// proved, after the path named, and whether more follow (`settings_held`, 1.61, #4088).
pub type Holding = Arc<
    dyn Fn(&Pinned, &str, Option<&str>) -> Result<(Vec<session::HeldSetting>, bool), String>
        + Send
        + Sync,
>;

/// The digest of what the runner holds now of the profile named, its settings' contents
/// ([`session::whole_settings_digest`]) with their modes, for the desktop a link proved, read off
/// its disk then; `None` where it keeps no such profile for it
/// (a start's `profile_held`, 1.99, #7863).
pub type Matching = Arc<dyn Fn(&Pinned, &str) -> Result<Option<String>, String> + Send + Sync>;

/// Hands a sign-in's redirect to the login waiting on the runner's loopback, and says whether it
/// took it (`sign_in_redirect`, 1.59, #4044).
pub type Delivering = Arc<dyn Fn(&str) -> Result<(), String> + Send + Sync>;

/// A runner's pairing, as its host serves it: who it is and whom it admits ([`Answering`]),
/// how the desktop it admits is taken out of its peers ([`Unpairing`]), how it keeps that
/// desktop's profiles ([`Keeping`]), forgets them ([`Forgetting`]) and names them ([`Listing`]),
/// says what it holds of one ([`Holding`]) and whether that is still as a start names it
/// ([`Matching`]), how it hands a login that desktop's browser's answer ([`Delivering`]),
/// and how it runs its own sign-in of one of that desktop's profiles ([`SigningIn`], 1.79).
#[derive(Clone)]
pub struct Pairing {
    pub answering: Answering,
    pub unpairing: Unpairing,
    pub keeping: Keeping,
    pub forgetting: Forgetting,
    pub deleting_own_folders: DeletingOwnFolders,
    pub listing: Listing,
    pub holding: Holding,
    pub matching: Matching,
    pub delivering: Delivering,
    pub signing_in: SigningIn,
}

/// The lock's file name beside `purlisd.sock`, the socket of a person's own config home.
pub const LOCK: &str = "purlisd.lock";

/// The window that started this host and runs its chats in its own process, by pid: a peer
/// below it is inside a chat, and the window itself is not (`local::Chats::holder`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window(pub u32);

/// Why a host did not start, or stopped.
#[derive(Debug, thiserror::Error)]
pub enum HostError {
    /// Another host of this user serves on this device (ADR 0068 §1: one per user per device).
    #[error(
        "a session host already serves this user on this device, at {}; this one exits and \
         leaves it serving",
        .socket.display()
    )]
    AlreadyServing { socket: PathBuf },
    /// The socket's folder, its lock, the socket or the credentials could not be made safely.
    #[error("the session host could not {doing} at {}: {why}", .at.display())]
    Unsafe {
        doing: &'static str,
        at: PathBuf,
        why: std::io::Error,
    },
    /// The listening socket failed.
    #[error("the session host's socket stopped accepting: {0}")]
    Accept(std::io::Error),
}

fn unsafe_at(doing: &'static str, at: &Path) -> impl FnOnce(std::io::Error) -> HostError {
    let at = at.to_path_buf();
    move |why| HostError::Unsafe { doing, at, why }
}

/// Serve the session protocol at `place` until `until` resolves or the window quits (`quit`),
/// then end every program it runs and remove the socket. `ready` is called once the host accepts. `window` is the window
/// that started this host, when one did: its chats, in its process or in this one, run below it.
/// `hosting` holds the programs, and the kill switch as it read it when it was made.
pub async fn serve(
    place: &Place,
    window: Option<Window>,
    hosting: Hosting,
    ready: impl FnOnce(),
    until: impl Future<Output = ()>,
) -> Result<(), HostError> {
    serve_answering(place, window, hosting, None, ready, until).await
}

/// [`serve`], and, for a runner's host, links from the desktop it is paired with on
/// [`Place::link`] (`pairing`): each is the link between hosts (ADR 0078 §3), served as
/// `remote-link` once its handshake proves the desktop's pinned key.
pub async fn serve_answering(
    place: &Place,
    window: Option<Window>,
    hosting: Hosting,
    pairing: Option<Pairing>,
    ready: impl FnOnce(),
    until: impl Future<Output = ()>,
) -> Result<(), HostError> {
    let folder = place.socket.parent().unwrap_or(Path::new("/"));
    let _private = purlis_same_user::PrivateDirectory::open(folder)
        .map_err(unsafe_at("make its folder this user's alone", folder))?;
    let _lock = lock(place)?;
    // The lock lives in a folder the system may clean of files nobody opened for days: a host
    // that answers on the socket serves, whether or not its lock file is still there.
    if answers(&place.socket) {
        return Err(HostError::AlreadyServing {
            socket: place.socket.clone(),
        });
    }
    // What the last host left running, settled before anyone is served (#2007): its lock is
    // ours now, so it is not writing its host record any more.
    let settling = hosting.clone();
    let _ = tokio::task::spawn_blocking(move || {
        settling.take_over_from_the_last_host();
        // Then the projects it is the home of, held before anyone is served (#10618).
        settling.open_its_projects();
    })
    .await;
    let listener = bind(&place.socket)?;
    let links = match pairing {
        Some(pairing) => Some((bind(&place.link())?, pairing)),
        None => None,
    };
    let credentials = Arc::new(
        Credentials::mint_into(&place.credentials)
            .map_err(unsafe_at("mint its credentials", &place.credentials))?,
    );
    let hosting = hosting.started_by(window);
    // A stop written elsewhere is heard with no window there, as the host starts and every few
    // seconds while it serves; every start looks first too (#2190).
    let heeding = tokio::spawn(hosting.clone().heed_stops_written_elsewhere());
    #[cfg(target_os = "linux")]
    let keeping = tokio::spawn(hosting.clone().keep_what_changes());
    // Its chats' build outputs, cleared with no desktop linked (#10748): once the chats the last
    // host left are listed again.
    let clearing = hosting.clears_as_it_serves();
    // The phones' route (#9759), which listens on nothing until the person turns it on.
    let routing = hosting.route().map(|route| {
        tokio::spawn(crate::phones::route::keep(
            hosting.clone(),
            Arc::clone(route),
        ))
    });
    let answering_links = links
        .map(|(listener, pairing)| tokio::spawn(answer_links(listener, pairing, hosting.clone())));
    ready();

    let served = accept(&listener, &credentials, &hosting, until).await;
    drop(clearing);
    heeding.abort();
    #[cfg(target_os = "linux")]
    keeping.abort();
    if let Some(routing) = routing {
        routing.abort();
    }
    if let Some(answering_links) = answering_links {
        answering_links.abort();
    }
    // A host only started again leaves its chats to the next one (#10269). Quitting still ends
    // every chat (ADR 0068 §2), as does the grace period passing.
    let ending = hosting.clone();
    let _ = tokio::task::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        if ending.leaves_its_programs() {
            return;
        }
        ending.end_all();
    })
    .await;
    // The lock is still held, so the socket at the path is this host's.
    let _ = std::fs::remove_file(&place.socket);
    let _ = std::fs::remove_file(place.link());
    served
}

/// Answers each link on a runner's link socket: as `remote-link`, from the one desktop
/// `pairing` names, through the link between hosts' handshake. Nothing else is served there.
async fn answer_links(listener: Listener, pairing: Pairing, hosting: Hosting) {
    loop {
        let peer = match listener.accept().await {
            Ok(Ok(peer)) => peer,
            Ok(Err(not_this_user)) => {
                say(&format!("a link was refused: {not_this_user}"));
                continue;
            }
            Err(why) => {
                say(&format!("the link socket stopped accepting: {why}"));
                return;
            }
        };
        // What the runner keeps is read off the runtime: two files, read as each link arrives.
        let reading = Arc::clone(&pairing.answering);
        let paired = tokio::task::spawn_blocking(move || reading())
            .await
            .unwrap_or_else(|why| Err(format!("its pairing could not be read: {why}")));
        let (ours, desktop) = match paired {
            Ok(Some(paired)) => paired,
            Ok(None) => {
                say("a link was refused: this runner is not paired with a desktop");
                continue;
            }
            Err(why) => {
                say(&format!("a link was refused: {why}"));
                continue;
            }
        };
        let hosting = hosting.clone();
        let unpairing = Arc::clone(&pairing.unpairing);
        let keeping = Arc::clone(&pairing.keeping);
        let forgetting = Arc::clone(&pairing.forgetting);
        let deleting_own_folders = Arc::clone(&pairing.deleting_own_folders);
        let listing = Arc::clone(&pairing.listing);
        let holding = Arc::clone(&pairing.holding);
        let matching = Arc::clone(&pairing.matching);
        let delivering = Arc::clone(&pairing.delivering);
        let signing_in = Arc::clone(&pairing.signing_in);
        tokio::spawn(async move {
            let chats = Arc::new(hosting.clone());
            match hostlink::answer_local(
                peer,
                &chats,
                Handshake::THIS_BUILD,
                &ours,
                &desktop,
                Liveness::default(),
            )
            .await
            {
                Ok(answered) => {
                    let unpaired = Arc::new(tokio::sync::Notify::new());
                    let paired = PairedLink {
                        hosting,
                        desktop,
                        unpairing,
                        keeping,
                        forgetting,
                        deleting_own_folders,
                        staged: std::sync::Mutex::default(),
                        listing,
                        holding,
                        matching,
                        delivering,
                        signing_in,
                        sign_ins: SignIns::default(),
                        unpaired: Arc::clone(&unpaired),
                    };
                    let serving = session::serve(answered.link, paired, None);
                    tokio::pin!(serving);
                    // A desktop that unpaired is linked no more: its link ends once its
                    // `done` has had time to go out, whether or not it closes the link itself.
                    tokio::select! {
                        _ = &mut serving => {}
                        () = unpaired.notified() => {
                            let _ = tokio::time::timeout(UNPAIRED_LINK_ENDS, &mut serving).await;
                        }
                    }
                }
                Err(refused) => say(&format!("a link was refused: {refused}")),
            }
        });
    }
}

/// The session protocol on a link from the desktop a runner is paired with: the host's own,
/// `unpair` (1.25, #2525), which takes that desktop, the one the handshake proved, out of the
/// runner's peers, `keep_profile` (1.43, #2049), which keeps one of its profiles here, its
/// settings staged on this link first (`stage_profile_settings`, 1.56, #4081),
/// `forget_profile` (1.52, #4047), which forgets one, `kept_profiles` (1.57, #4060), which
/// names the ones kept, `settings_held` (1.61, #4088), which says what it holds of one, and
/// `sign_in_redirect` (1.59, #4044), which hands a login here its browser's answer, and
/// `start_sign_in` and the commands of that sign-in (1.79), which run this runner's own sign-in of
/// one of its profiles, held to the link.
struct PairedLink {
    hosting: Hosting,
    desktop: Pinned,
    unpairing: Unpairing,
    keeping: Keeping,
    forgetting: Forgetting,
    deleting_own_folders: DeletingOwnFolders,
    /// The settings staged on this link: in memory, so they end with it.
    staged: std::sync::Mutex<session::StagedSettings>,
    listing: Listing,
    holding: Holding,
    matching: Matching,
    delivering: Delivering,
    signing_in: SigningIn,
    /// The sign-ins this link runs: they end with it.
    sign_ins: SignIns,
    /// Told once the desktop is unpaired, so its link ends.
    unpaired: Arc<tokio::sync::Notify>,
}

/// How long the link of a desktop that unpaired stays open after its answer, for the answer to
/// reach it.
const UNPAIRED_LINK_ENDS: std::time::Duration = std::time::Duration::from_secs(2);

impl PairedLink {
    /// `unpair` (1.25): the desktop the handshake proved taken out of the runner's peers.
    async fn unpair(&self) -> Result<session::Answer, session::Refusal> {
        let (unpairing, desktop) = (Arc::clone(&self.unpairing), self.desktop.clone());
        let unpaired = tokio::task::spawn_blocking(move || unpairing(&desktop))
            .await
            .unwrap_or_else(|why| Err(format!("the unpairing did not finish: {why}")));
        match unpaired {
            Ok(()) => {
                say("the desktop this runner was paired with unpaired it");
                self.unpaired.notify_one();
                Ok(session::Answer::Done)
            }
            Err(why) => Err(session::Refusal {
                code: session::NOT_STARTED.into(),
                why,
                data: None,
            }),
        }
    }

    /// What this link has staged, taken: a keep, or a refused batch, starts the next afresh.
    fn staged(&self) -> session::StagedSettings {
        std::mem::take(
            &mut *self
                .staged
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        )
    }

    /// `stage_profile_settings` (1.56, #4081): part of a profile's settings, held on this link.
    /// A batch refused drops all of them, so nothing of them can be kept.
    fn stage(&self, batch: session::SettingsBatch) -> Result<session::Answer, session::Refusal> {
        let mut staged = self
            .staged
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match staged.add(batch) {
            Ok(()) => Ok(session::Answer::Done),
            Err(why) => {
                *staged = session::StagedSettings::default();
                Err(session::Refusal {
                    code: session::NOT_STARTED.into(),
                    why,
                    data: None,
                })
            }
        }
    }

    /// `keep_profile` (1.43, #2049): the desktop's profile kept here, off the runtime, since
    /// its harness is asked whether it is signed in. Settings staged for it (#4081) are kept as
    /// the same settings sent with it are, checked whole.
    async fn keep(
        &self,
        mut profile: session::ProfileToKeep,
    ) -> Result<session::Answer, session::Refusal> {
        let staged = self.staged();
        if let Some(files) = profile.settings_staged.take() {
            let refused = |why| session::Refusal {
                code: session::NOT_STARTED.into(),
                why,
                data: None,
            };
            if profile.settings.is_some() {
                return Err(refused(
                    "a profile's settings came both staged and with it".to_owned(),
                ));
            }
            profile.settings = Some(staged.finished(&profile.name, files).map_err(refused)?);
        }
        let (keeping, desktop) = (Arc::clone(&self.keeping), self.desktop.clone());
        tokio::task::spawn_blocking(move || keeping(&desktop, profile))
            .await
            .unwrap_or_else(|why| Err(format!("the profile was not kept: {why}")))
            .map(|standing| session::Answer::ProfileKept { standing })
            .map_err(|why| session::Refusal {
                code: session::NOT_STARTED.into(),
                why,
                data: None,
            })
    }

    /// `forget_profile` (1.52, #4047): the desktop's profile forgotten here, off the runtime,
    /// since its folder is deleted.
    async fn forget(&self, name: String) -> Result<session::Answer, session::Refusal> {
        // A chat running on it here keeps its folder and sign-in: it ends first. Held on the
        // blocking thread, so a link that ends mid-delete does not let go of it (#4142).
        let held = self.held_to_forget(&name).await?;
        let (forgetting, desktop) = (Arc::clone(&self.forgetting), self.desktop.clone());
        tokio::task::spawn_blocking(move || {
            let _held = held;
            forgetting(&desktop, &name)
        })
        .await
        .unwrap_or_else(|why| Err(format!("the profile was not forgotten: {why}")))
        .map(|()| session::Answer::Done)
        .map_err(|why| session::Refusal {
            code: session::NOT_STARTED.into(),
            why,
            data: None,
        })
    }

    /// The profile `name` held for forgetting, with the harness whose own folders that deletes
    /// (#4142). What cannot be told is refused, since a folder deleted under a chat does not come
    /// back.
    async fn held_to_forget(
        &self,
        name: &str,
    ) -> Result<crate::hosting::HeldToForget, session::Refusal> {
        let refused = |why: String| session::Refusal {
            code: session::NOT_STARTED.into(),
            why,
            data: None,
        };
        let (deleting, desktop, asked) = (
            Arc::clone(&self.deleting_own_folders),
            self.desktop.clone(),
            name.to_owned(),
        );
        let own_folders = tokio::task::spawn_blocking(move || deleting(&desktop, &asked))
            .await
            .unwrap_or_else(|why| Err(format!("the profile was not forgotten: {why}")))
            .map_err(refused)?;
        self.hosting
            .hold_to_forget(name, own_folders.as_deref())
            .map_err(|why| refused(why.to_owned()))
    }

    /// `kept_profiles` (1.57, #4060): the desktop's profiles kept here, by name, read off the
    /// runtime.
    async fn list(&self) -> Result<session::Answer, session::Refusal> {
        let (listing, desktop) = (Arc::clone(&self.listing), self.desktop.clone());
        tokio::task::spawn_blocking(move || listing(&desktop))
            .await
            .unwrap_or_else(|why| Err(format!("the profiles kept here were not read: {why}")))
            .map(|names| session::Answer::Profiles { names })
            .map_err(|why| session::Refusal {
                code: session::NOT_STARTED.into(),
                why,
                data: None,
            })
    }

    /// `settings_held` (1.61, #4088): what is kept here of the desktop's profile, read off the
    /// runtime, since each file is read and digested.
    async fn held(
        &self,
        profile: String,
        after: Option<String>,
    ) -> Result<session::Answer, session::Refusal> {
        let (holding, desktop) = (Arc::clone(&self.holding), self.desktop.clone());
        tokio::task::spawn_blocking(move || holding(&desktop, &profile, after.as_deref()))
            .await
            .unwrap_or_else(|why| Err(format!("the settings here were not read: {why}")))
            .map(|(files, more)| session::Answer::SettingsHeld { files, more })
            .map_err(|why| session::Refusal {
                code: session::NOT_STARTED.into(),
                why,
                data: None,
            })
    }

    /// **A chat's start that names the settings its profile was last kept with** (1.99, #7863):
    /// started only where what this runner holds of that profile for the desktop the link proved,
    /// read off its disk now, comes to them; else refused [`session::PROFILE_CHANGED`], with
    /// nothing started, so the desktop keeps the profile again (ADR 0078 as amended 2026-11-27).
    async fn start_if_held(
        &self,
        start: Box<session::StartProgram>,
        peer: &session::Peer,
    ) -> Result<session::Answer, session::Refusal> {
        let changed = |why: String| session::Refusal {
            code: session::PROFILE_CHANGED.into(),
            why,
            data: None,
        };
        let (Some(profile), Some(named)) = (start.profile.clone(), start.profile_held.clone())
        else {
            return Err(changed(
                "the start names the settings of no profile it runs on, so nothing was started"
                    .into(),
            ));
        };
        let (matching, desktop) = (Arc::clone(&self.matching), self.desktop.clone());
        let held = tokio::task::spawn_blocking(move || matching(&desktop, &profile))
            .await
            .unwrap_or_else(|why| Err(format!("the settings here were not read: {why}")))
            .map_err(changed)?;
        if held.as_deref() != Some(named.as_str()) {
            return Err(changed(
                "the profile's settings on this runner are not the ones it was last kept with, \
                 so nothing was started"
                    .into(),
            ));
        }
        session::Host::call(&self.hosting, session::Command::StartProgram(start), peer).await
    }

    /// `sign_in_redirect` (1.59, #4044): the desktop's browser's answer handed to the login
    /// waiting here, off the runtime, since the login signs in with its vendor before it answers.
    async fn deliver(&self, target: String) -> Result<session::Answer, session::Refusal> {
        let delivering = Arc::clone(&self.delivering);
        tokio::task::spawn_blocking(move || delivering(&target))
            .await
            .unwrap_or_else(|why| Err(format!("the redirect was not handed on: {why}")))
            .map(|()| session::Answer::Done)
            .map_err(|why| session::Refusal {
                code: session::NOT_STARTED.into(),
                why,
                data: None,
            })
    }
}

impl session::Host for PairedLink {
    async fn call(
        &self,
        command: session::Command,
        peer: &session::Peer,
    ) -> Result<session::Answer, session::Refusal> {
        // The desktop's stop and re-arm are journalled on the runner by the link (#2051).
        let switching = match command {
            session::Command::StopAll => Some(false),
            session::Command::Rearm => Some(true),
            _ => None,
        };
        if let Some(rearm) = switching {
            let answer = session::Host::call(&self.hosting, command, peer).await;
            if let Ok(session::Answer::KillSwitch(switch)) = &answer {
                let changed = if rearm {
                    !switch.stopped
                } else {
                    switch.stopped && !switch.already
                };
                if changed {
                    self.hosting
                        .switched_by_a_link(rearm, &self.desktop.device)
                        .await;
                }
            }
            return answer;
        }
        match command {
            session::Command::KeepProfile(profile) => self.keep(profile).await,
            session::Command::ForgetProfile { name } => self.forget(name).await,
            session::Command::StageProfileSettings(batch) => self.stage(batch),
            session::Command::SettingsHeld { profile, after } => self.held(profile, after).await,
            session::Command::KeptProfiles => self.list().await,
            session::Command::StartProgram(start) if start.profile_held.is_some() => {
                self.start_if_held(start, peer).await
            }
            session::Command::SignInRedirect { target } => self.deliver(target.0).await,
            session::Command::StartSignIn(start) => {
                self.sign_ins
                    .start(&self.signing_in, &self.desktop, start)
                    .await
            }
            session::Command::SignInNext { sign_in } => self.sign_ins.next(sign_in).await,
            session::Command::SignInInput { sign_in, bytes } => {
                self.sign_ins.input(sign_in, bytes).await
            }
            session::Command::EndSignIn { sign_in } => Ok(self.sign_ins.end(sign_in)),
            session::Command::Unpair => self.unpair().await,
            command => session::Host::call(&self.hosting, command, peer).await,
        }
    }

    async fn elicits_a_secret(&self, chat: &str, ask: &str) -> bool {
        session::Host::elicits_a_secret(&self.hosting, chat, ask).await
    }

    async fn link_ended(&self, peer: &session::Peer) {
        session::Host::link_ended(&self.hosting, peer).await
    }

    async fn subscribe(
        &self,
        since: session::Since,
        peer: &session::Peer,
    ) -> Result<tokio::sync::mpsc::Receiver<session::Pushed>, session::Refusal> {
        session::Host::subscribe(&self.hosting, since, peer).await
    }
}

/// The folder's lock, held for as long as the host serves: an exclusive `flock`, which the
/// kernel lets go of however the host ends. Made `0600`, never through a link.
fn lock(place: &Place) -> Result<File, HostError> {
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_CLOEXEC)
        .open(&place.lock)
        .map_err(unsafe_at("open its lock", &place.lock))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err(HostError::AlreadyServing {
            socket: place.socket.clone(),
        }),
        Err(TryLockError::Error(why)) => Err(unsafe_at("take its lock", &place.lock)(why)),
    }
}

/// **Whether a host listens on `socket` now**: something accepts a connection on it. A socket
/// file a host that ended left behind refuses one, and so does a path with no socket.
pub fn answers(socket: &Path) -> bool {
    std::os::unix::net::UnixStream::connect(socket).is_ok()
}

/// The socket, bound where a host that ended left none, and made `0600`.
fn bind(socket: &Path) -> Result<Listener, HostError> {
    match std::fs::remove_file(socket) {
        Ok(()) => {}
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => {}
        Err(why) => return Err(unsafe_at("remove the socket a host left", socket)(why)),
    }
    let bound = std::os::unix::net::UnixListener::bind(socket)
        .map_err(unsafe_at("bind its socket", socket))?;
    std::fs::set_permissions(socket, std::fs::Permissions::from_mode(0o600))
        .map_err(unsafe_at("make its socket this user's alone", socket))?;
    bound
        .set_nonblocking(true)
        .and_then(|()| tokio::net::UnixListener::from_std(bound))
        .map(Listener::new)
        .map_err(unsafe_at("listen on its socket", socket))
}

async fn accept(
    listener: &Listener,
    credentials: &Arc<Credentials>,
    hosting: &Hosting,
    until: impl Future<Output = ()>,
) -> Result<(), HostError> {
    tokio::pin!(until);
    loop {
        let accepted = tokio::select! {
            () = &mut until => return Ok(()),
            // The window quit: every program has ended as a quit, and the host stops (#2006).
            () = hosting.until_it_quits() => return Ok(()),
            accepted = listener.accept() => accepted.map_err(HostError::Accept)?,
        };
        match accepted {
            Ok(peer) => {
                let credentials = Arc::clone(credentials);
                let hosting = hosting.clone();
                let pid = peer.pid();
                tokio::spawn(async move {
                    let chats = Arc::new(hosting.clone());
                    match link::serve(peer, hosting.speaks(), &credentials, &chats).await {
                        Ok(link) => {
                            // The window, back after the one that started this host went: it
                            // holds the chats as that one did (#2006).
                            if link.scope() == Scope::LocalUi && !hosting.a_window_linked_from(pid)
                            {
                                say("a window's link was refused: this host has taken as many \
                                     windows as it holds");
                                return;
                            }
                            if link.scope() == Scope::LocalUi {
                                hosting.meets_a_window_of(link.build());
                            }
                            // Its first command says whether it is this host's or relayed to
                            // a runner this machine keeps (`relay_to`, 1.33, #2679).
                            let _ =
                                session::serve(link, crate::routing::Routed::new(hosting), None)
                                    .await;
                        }
                        Err(refused) => say(&format!("a connection was refused: {refused}")),
                    }
                });
            }
            Err(not_this_user) => say(&format!("a connection was refused: {not_this_user}")),
        }
    }
}
