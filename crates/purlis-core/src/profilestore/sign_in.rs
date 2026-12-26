// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A subscription profile is signed in through its harness's own flow** (#2035, ADR 0095 §3).
//!
//! Signing in runs the harness's own sign-in command (`claude auth login`, `codex login`,
//! `opencode auth login`) with the profile's folder variables set, in a terminal the person
//! drives: a shell tab in the window, or their own terminal with `purlis profile sign-in`. The
//! harness keeps what it signs in with in the profile's folder. purlis never copies, keeps or says
//! what is in a file it writes ([`Login`]), and reads what it prints only where it drives it with
//! no terminal: for its page, its prompt and its words of refusal ([`driven`], #4042).
//!
//! **Whether a profile is signed in is the harness's own answer** ([`standing`]): its status
//! command's exit status where it has one (Claude Code's `auth status`, Codex's
//! `login status`), with nothing it prints read. Where that says signed out and its sign-in file is
//! still there, the file is read for whether a usable sign-in is in it, never for its value
//! (`usable`, #10472): with none, it is signed out. A harness with no such command is asked by
//! whether its credential file is there, by its name alone (opencode's `auth.json`), never opened.
//! Each harness's words are here, beside [`crate::harness_declaration`]'s own list of sign-in
//! variables, not yet declaration data. A [`Look`] can run a program, look for a name, and say that
//! a file holds no sign-in, and none gives what a file holds.
//!
//! **A chat is refused only where the harness says it is signed out** ([`refusal`]), and only
//! on a profile purlis made: an adopted folder is signed in by the person's own sign-in and is
//! never asked, and a built-in or a clone's profile runs as it always did. A harness that cannot
//! tell, or does not answer in time, never stops a chat that might work. A refused start
//! leaves one wait per project and profile ([`waits_on`], [`waiting`]), which the window shows
//! as one Ask, "Sign in <profile>", until the harness says it is signed in or the person
//! dismisses it.
//!
//! **What a harness says is remembered for a minute** ([`REMEMBERED`]), so many chats opened at
//! once ask it once; Sign in forgets it ([`forget`]).
//!
//! **opencode is signed in to a plan its declaration lists** ([`providers`], `[sign_in] plans`,
//! #2039): ChatGPT or GitHub Copilot, by its own `--provider`, and never Anthropic, whose plan
//! only Claude Code's own declaration may list.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use super::MachineProfile;
use crate::harness_declaration::Plan;
use crate::profiles::{Profile, Source};

/// How long a status command has to answer: as long as a program's `--version`
/// ([`crate::sandbox::program::PATIENCE`]), since a program the system has not seen before is
/// assessed on its first run.
pub const PATIENCE: Duration = crate::sandbox::program::PATIENCE;

/// Whether a profile is signed in on this device, as its harness says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// The harness says it is signed in.
    SignedIn,
    /// The harness says it is not: a chat on it is refused, with Sign in as the way out.
    SignedOut,
    /// The harness did not say, or has no way to: a chat on it starts.
    CannotTell,
    /// The runner is fetching the harness version the profile pins (#4008), which a look
    /// started, so its harness cannot say yet: a chat on it starts, as where it cannot tell.
    Fetching,
}

/// **What `purlis profile sign-in <name> --check` exits with where it answers otherwise than
/// signed in** (#4113): a desktop reads these, never the words beside them. It exits 0 for signed
/// in, and 1 where it could not answer at all. `docker exec` and `kubectl exec` pass them on.
pub mod check_exit {
    /// Its harness says it is not signed in.
    pub const SIGNED_OUT: u8 = 3;
    /// Its harness cannot tell.
    pub const CANNOT_TELL: u8 = 4;
    /// Its harness is still being fetched, so it cannot say yet.
    pub const FETCHING: u8 = 5;
    /// This device keeps no profile of that name.
    pub const NOT_KEPT: u8 = 6;
}

impl Standing {
    /// What `--check` exits with for this answer ([`check_exit`]).
    pub fn check_exit(self) -> u8 {
        match self {
            Standing::SignedIn => 0,
            Standing::SignedOut => check_exit::SIGNED_OUT,
            Standing::CannotTell => check_exit::CANNOT_TELL,
            Standing::Fetching => check_exit::FETCHING,
        }
    }

    /// The word the window and the command line say it by.
    pub fn word(self) -> &'static str {
        match self {
            Self::SignedIn => "signed-in",
            Self::SignedOut => "signed-out",
            Self::CannotTell => "cannot-tell",
            Self::Fetching => "fetching",
        }
    }
}

/// What purlis may do to tell whether a profile is signed in: run a program and see how it
/// exits, look for a name, and say whether a file holds a usable sign-in. Nothing here gives what
/// a file holds, and nothing a program prints is kept.
pub trait Look {
    /// The exit status of `program`, found where a chat's program is found, run with `args`,
    /// `env` set over this process's own environment, its input empty and its output thrown
    /// away; `None` where it could not be found or run, was ended by a signal, or did not end
    /// within [`PATIENCE`].
    fn status(&self, program: &str, args: &[&str], env: &[(String, String)]) -> Option<i32>;
    /// [`Look::status`], ended where it has not answered within `patience`: what a check holding
    /// a lock is given ([`PATIENCE_UNDER_LOCK`]). A look with no clock of its own answers as
    /// [`Look::status`] does.
    fn status_within(
        &self,
        program: &str,
        args: &[&str],
        env: &[(String, String)],
        patience: Duration,
    ) -> Option<i32> {
        let _ = patience;
        self.status(program, args, env)
    }
    /// Whether something is at `path`, by its name, without opening it.
    fn is_there(&self, path: &Path) -> bool;
    /// **Whether the file at `path` was read and holds no usable sign-in** (#10472): nothing, no
    /// JSON, or JSON with none of `tokens`, each the keys down to one, there and not blank. A
    /// file that could not be read is not known to hold none. A look with no disk of its own knows
    /// of none.
    fn holds_no_sign_in(&self, path: &Path, tokens: &[&[&str]]) -> bool {
        let _ = (path, tokens);
        false
    }
    /// **The program of the version `record` is pinned to, where this machine installs it**
    /// (#3446, #4007): on a runner keeping it for its desktop with a pin, that version once it
    /// is installed, which a status is asked of in place of a harness on `PATH`. `None` for
    /// every other profile and machine, and while the version is still being fetched.
    fn pinned_program(&self, record: &MachineProfile) -> Option<PathBuf> {
        let _ = record;
        None
    }
    /// **Whether the version `record` is pinned to is being fetched** (#4008) by a fetch a look
    /// started ([`Look::pinned_program`]): what tells a runner's "fetching" from "cannot tell".
    fn fetching(&self, record: &MachineProfile) -> bool {
        let _ = record;
        false
    }
}

/// This machine: programs run for real, and names looked for on its disk.
pub struct ThisMachine;

impl Look for ThisMachine {
    fn status(&self, program: &str, args: &[&str], env: &[(String, String)]) -> Option<i32> {
        self.status_within(program, args, env, PATIENCE)
    }

    fn status_within(
        &self,
        program: &str,
        args: &[&str],
        env: &[(String, String)],
        patience: Duration,
    ) -> Option<i32> {
        use std::process::{Command, Stdio};
        let program = crate::programs::resolve(program).ok()?;
        let mut command = Command::new(program);
        command
            .args(args)
            .envs(env.iter().map(|(n, v)| (n, v)))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let mut child = crate::forklock::spawn(&mut command).ok()?;
        let until = Instant::now() + patience;
        loop {
            match child.try_wait() {
                Ok(Some(status)) => return status.code(),
                Ok(None) if Instant::now() < until => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
            }
        }
    }

    fn is_there(&self, path: &Path) -> bool {
        std::fs::symlink_metadata(path).is_ok()
    }

    fn holds_no_sign_in(&self, path: &Path, tokens: &[&[&str]]) -> bool {
        usable::holds_none(path, tokens)
    }

    fn pinned_program(&self, record: &MachineProfile) -> Option<PathBuf> {
        super::installs::for_a_look(record)
    }

    fn fetching(&self, record: &MachineProfile) -> bool {
        super::installs::fetching_for_a_look(record)
    }
}

/// How a harness's status is told.
enum Status {
    /// Its own command, run in the profile's folder: exit 0 signed in; 1 signed out, with no
    /// usable sign-in in the file of the name `sign_in` in its config folder.
    Command {
        words: &'static [&'static str],
        sign_in: &'static str,
        /// The keys down to each thing in that file it can sign in by: one there and not blank
        /// is a usable sign-in.
        tokens: &'static [&'static [&'static str]],
        /// The state file in its config folder that the command may save as it starts, run
        /// holding that file's lock so it leaves no lock behind ([`asked_holding_the_lock`]).
        saves: Option<&'static str>,
    },
    /// A file of this name under its own folder in the profile's data folder: there, it is
    /// signed in; not there, it may still run on a model that needs no sign-in.
    Named {
        own: &'static str,
        file: &'static str,
    },
}

/// A harness's own sign-in, and how its status is told.
struct Flow {
    kind: &'static str,
    /// The words after its program that sign it in, in its own terminal flow.
    login: &'static [&'static str],
    /// The words after its program that sign it out, its own; none where it asks which in a
    /// terminal, as opencode's does.
    logout: Option<&'static [&'static str]>,
    /// The words after its program of a sign-out that asks which sign-in goes, so runs only in a
    /// terminal the person answers in (#4124): opencode's.
    logout_asks: Option<&'static [&'static str]>,
    /// The flag that names the provider, followed by one of [`providers`]' ids, for a harness
    /// whose declaration lists plans. Empty for one that serves its own vendor's plan alone.
    provider_flag: &'static str,
    /// The words that ask for its browser and its device-code flow by name ([`Way`]), and the
    /// plan they are its words for, for a harness that serves several.
    browser: &'static [&'static str],
    device: &'static [&'static str],
    ways_of: Option<&'static str>,
    status: Status,
}

/// **Which of a harness's sign-in flows is asked for** (#4044).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Way {
    /// Its own default, or the list it asks from in a terminal.
    #[default]
    Asked,
    /// Its browser flow, with no list to answer: how purlis drives it.
    Browser,
    /// Its device-code flow: what is left where the browser's answer cannot reach the login.
    Device,
}

impl Way {
    /// The way `word` names, as `--way` is given it.
    pub fn named(word: &str) -> Option<Self> {
        match word {
            "browser" => Some(Self::Browser),
            "device" => Some(Self::Device),
            _ => None,
        }
    }
}

/// The harnesses purlis ships, each by its own documentation and help: Claude Code 2.1's
/// `auth login` and `auth status`, Codex's `login` and `login status`, and opencode's
/// `auth login`, which keeps what it signs in with in `opencode/auth.json` under its data
/// folder and has no status that says signed out.
const FLOWS: [Flow; 3] = [
    Flow {
        kind: "claude",
        login: &["auth", "login"],
        logout: Some(&["auth", "logout"]),
        logout_asks: None,
        provider_flag: "",
        browser: &[],
        device: &[],
        ways_of: None,
        status: Status::Command {
            words: &["auth", "status"],
            sign_in: ".credentials.json",
            tokens: &[
                &["claudeAiOauth", "accessToken"],
                &["claudeAiOauth", "refreshToken"],
            ],
            saves: Some(crate::sandbox::claude_wrap::STATE_FILE),
        },
    },
    Flow {
        kind: "codex",
        login: &["login"],
        logout: Some(&["logout"]),
        logout_asks: None,
        provider_flag: "",
        browser: &[],
        // Codex's own answer for a remote machine; beta, and its account may have it off.
        device: &["--device-auth"],
        ways_of: None,
        status: Status::Command {
            words: &["login", "status"],
            sign_in: "auth.json",
            // What `codex login` keeps: a plan's tokens, or the API key it was given.
            tokens: &[
                &["tokens", "access_token"],
                &["tokens", "refresh_token"],
                &["OPENAI_API_KEY"],
            ],
            saves: None,
        },
    },
    Flow {
        kind: "opencode",
        login: &["auth", "login"],
        logout: None,
        logout_asks: Some(&["auth", "logout"]),
        // opencode 1.18.33's `auth login --provider`: provider selection skipped.
        provider_flag: "--provider",
        // Its `--method` names one of the list's labels; these are its ChatGPT plan's.
        browser: &["--method", "ChatGPT Pro/Plus (browser)"],
        device: &["--method", "ChatGPT Pro/Plus (headless)"],
        ways_of: Some("openai"),
        status: Status::Named {
            own: "opencode",
            file: "auth.json",
        },
    },
];

fn flow(kind: &str) -> Option<&'static Flow> {
    FLOWS.iter().find(|flow| flow.kind == kind)
}

/// The plans a subscription of harness `kind` is signed in to, where it serves several and
/// purlis names the one: its declaration's `[sign_in] plans` (#2039), opencode's ChatGPT and
/// GitHub Copilot, and never a Claude plan but in Claude Code's own. Empty for a harness that
/// serves its own vendor's plan alone, or one purlis does not ship.
pub fn providers(kind: &str) -> &'static [Plan] {
    if flow(kind).is_none() {
        return &[];
    }
    crate::harness_declaration::builtin(kind).map_or(&[], |declared| &declared.sign_in.plans)
}

/// **Whether `provider` may be named for a sign-in of harness `kind`** (#2049): none, or one of
/// its plans ([`providers`]); anything else is refused in words, and nothing is typed.
pub fn plan_named(kind: &str, provider: Option<&str>) -> Result<(), String> {
    match provider {
        Some(provider) if !providers(kind).iter().any(|plan| plan.provider == provider) => {
            Err(format!(
                "'{}' is no plan {kind} signs in to, so no sign-in was typed.",
                crate::shown::short(provider)
            ))
        }
        _ => Ok(()),
    }
}

/// The value `profile` sets its harness's `variable` to, from its declared folder variables.
fn folder(profile: &Profile, variable: Option<&str>) -> Option<PathBuf> {
    let variable = variable?;
    profile
        .env
        .iter()
        .find(|(name, _)| name == variable)
        .map(|(_, value)| PathBuf::from(value))
}

/// The config folder `profile` names for its harness, by its declared variable.
fn config_folder(profile: &Profile) -> Option<PathBuf> {
    crate::harness_declaration::builtin(&profile.kind)
        .and_then(|d| folder(profile, d.folders.config_env.as_deref()))
}

/// **Whether `profile` is signed in on this device**, as its harness says it through `look`.
pub fn standing(profile: &Profile, look: &dyn Look) -> Standing {
    let Some(flow) = flow(&profile.kind) else {
        return Standing::CannotTell;
    };
    match flow.status {
        Status::Command {
            words,
            sign_in,
            tokens,
            saves,
        } => {
            let Some(program) = program_of(profile) else {
                return Standing::CannotTell;
            };
            let asked = |patience| look.status_within(&program, words, &profile.env, patience);
            let said = match saves {
                Some(state) => asked_holding_the_lock(profile, state, asked),
                None => asked(PATIENCE),
            };
            match said {
                Some(0) => Standing::SignedIn,
                // A program that failed for its own reasons answers one too: signed out only
                // with no usable sign-in of its in its folder.
                Some(1) => {
                    let config = config_folder(profile).or_else(|| {
                        let home = crate::profiles::home()?;
                        super::defaults(&profile.kind, &home).map(|(config, ..)| config)
                    });
                    if config
                        .map(|config| config.join(sign_in))
                        .is_some_and(|file| {
                            look.is_there(&file) && !look.holds_no_sign_in(&file, tokens)
                        })
                    {
                        Standing::CannotTell
                    } else {
                        Standing::SignedOut
                    }
                }
                _ => Standing::CannotTell,
            }
        }
        Status::Named { own, file } => {
            let data = crate::harness_declaration::builtin(&profile.kind)
                .and_then(|d| folder(profile, d.folders.data_env.as_deref()));
            match data {
                Some(data) if look.is_there(&data.join(own).join(file)) => Standing::SignedIn,
                _ => Standing::CannotTell,
            }
        }
    }
}

/// **How long a status command waits for the lock on its state file** (#8057): about as long
/// as Claude Code 2.1.332 itself waits for a held one before it saves without it. Only a holder
/// that keeps it past that, or a lock left by another run, is not waited for: the command is
/// asked without the lock then, as it was before.
pub const CHECK_LOCK_WAIT: Duration = Duration::from_secs(1);

/// **What `asked` answers, asked holding the lock on the state file `state` in `profile`'s
/// config folder** (#8057), where the profile names that folder.
///
/// Claude Code 2.1.332's `auth status` saves its first-run marks into a state file that lacks
/// them (a new profile's, or one a keep wrote), under its own lock on the file, and then exits
/// with that lock often still there. The chat started or the keep made next found it fresh, and
/// waited for it to turn stale, up to
/// [`STATE_LOCK_STALE`](crate::sandbox::claude_wrap::STATE_LOCK_STALE). Holding the lock, purlis
/// leaves the command none of its own to make: it waits for the lock, saves without it, and
/// answers as it would have. It saves nothing where the file has its marks, and then holding the
/// lock costs it nothing. purlis lets go of only the lock it made itself.
///
/// A profile that names no config folder is asked without the lock, since its state file is the
/// home's, which purlis does not hold.
fn asked_holding_the_lock(
    profile: &Profile,
    state: &str,
    asked: impl FnOnce(Duration) -> Option<i32>,
) -> Option<i32> {
    match config_folder(profile) {
        Some(config) => crate::sandbox::claude_wrap::holding_state_lock(
            &config.join(state),
            CHECK_LOCK_WAIT,
            |held| asked(if held { PATIENCE_UNDER_LOCK } else { PATIENCE }),
        ),
        None => asked(PATIENCE),
    }
}

/// **How long a status command run holding the lock on its state file has to answer** (#8057):
/// short of the lock's stale mark by more than a second, so that the lock is let go of before
/// anyone could take it over as left behind. A check that has not answered by then is ended, and
/// its harness cannot tell.
pub const PATIENCE_UNDER_LOCK: Duration = Duration::from_secs(8);

/// How long what a harness said of a profile is remembered.
pub const REMEMBERED: Duration = Duration::from_secs(60);

/// What each profile's harness said, by its kind and its folders, and when.
type Said = Vec<((String, Vec<(String, String)>), Standing, Instant)>;

static SAID: Mutex<Said> = Mutex::new(Vec::new());

fn key_of(profile: &Profile) -> (String, Vec<(String, String)>) {
    (profile.kind.clone(), profile.env.clone())
}

/// [`standing`], **as its harness said it within the last [`REMEMBERED`]**, or asked now and
/// remembered: what a chat's start and the window read, so reopening many chats on one profile
/// runs its status once.
pub fn standing_remembered(profile: &Profile, look: &dyn Look) -> Standing {
    standing_at(profile, look, Instant::now())
}

fn standing_at(profile: &Profile, look: &dyn Look, now: Instant) -> Standing {
    if let Some(said) = remembered_at(profile, now) {
        return said;
    }
    let key = key_of(profile);
    let said = standing(profile, look);
    let mut all = SAID.lock().unwrap_or_else(PoisonError::into_inner);
    all.retain(|(k, _, _)| *k != key);
    all.push((key, said, now));
    said
}

/// Forgets what `profile`'s harness said, so it is asked again: what Sign in does.
pub fn forget(profile: &Profile) {
    let key = key_of(profile);
    SAID.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .retain(|(k, _, _)| *k != key);
}

/// `profile`'s program, as its command names it.
fn program_of(profile: &Profile) -> Option<String> {
    let home = crate::profiles::home().unwrap_or_default();
    crate::profiles::expanded_command(profile, &home)
        .into_iter()
        .next()
}

/// **Why a chat on `profile` may not start, or `None`**: only a profile purlis made on this
/// machine, signed in by a subscription as far as purlis can see (no key or cloud switch it is
/// handed, by its `env` or by `passed`, the project's `[chat_env] pass`), whose harness says it
/// is signed out.
pub fn refusal(profile: &Profile, passed: &[String], look: &dyn Look) -> Option<String> {
    if profile.source != Source::Machine {
        return None;
    }
    let declared = crate::harness_declaration::builtin(&profile.kind)?;
    if declared.profile_sign_in(&profile.env, passed).is_some() {
        return None;
    }
    (standing_remembered(profile, look) == Standing::SignedOut).then(|| {
        format!(
            "the profile '{name}' is not signed in on {here}. Nothing was started. It waits in \
             the Inbox as Sign in {name}, which runs {title}'s own sign-in in a shell, or \
             run purlis profile sign-in {name} in your own terminal; then start the chat again.",
            name = crate::shown::short(&profile.name),
            here = super::this_device(),
            title = declared.title,
        )
    })
}

/// **Whether `said` is [`refusal`]'s**, as a runner's host answered a start with it (#4233): the
/// runner found the profile signed out only once the chat reached it, and it words that as a
/// machine of its own, which is not what the person on the desktop is to do.
pub fn is_refusal(said: &str) -> bool {
    said.contains("is not signed in on ") && said.contains("Nothing was started.")
}

/// **A profile a start was refused on**, waiting to be signed in: one per project and profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wait {
    /// The project the start was refused in.
    pub root: PathBuf,
    /// The profile, as the start read it.
    pub profile: Profile,
    /// Its harness as people call it: `Claude Code`.
    pub harness: String,
    /// When the first start was refused, in seconds since 1970.
    pub since: u64,
    /// When a start was last refused, to the instant: what a watcher compares (#4203).
    pub raised: Instant,
}

static WAITS: Mutex<Vec<Wait>> = Mutex::new(Vec::new());

/// Records that a start in the project at `root` was refused because `profile` is not signed
/// in: one wait per project and profile, however many starts were refused.
pub fn waits_on(root: &Path, profile: &Profile) {
    let harness = crate::harness_declaration::builtin(&profile.kind)
        .map_or_else(|| profile.kind.clone(), |d| d.title.clone());
    let mut all = WAITS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(wait) = all
        .iter_mut()
        .find(|w| w.root == root && w.profile.name == profile.name)
    {
        wait.raised = Instant::now();
        return;
    }
    all.push(Wait {
        root: root.to_path_buf(),
        profile: profile.clone(),
        harness,
        since: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs()),
        raised: Instant::now(),
    });
}

/// What `profile`'s harness said within the last [`REMEMBERED`] before `now`, if it said.
fn remembered_at(profile: &Profile, now: Instant) -> Option<Standing> {
    let key = key_of(profile);
    SAID.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .find(|(k, _, at)| *k == key && now.saturating_duration_since(*at) < REMEMBERED)
        .map(|(_, said, _)| *said)
}

/// **The profiles the project at `root` waits on to be signed in**, oldest first, as their
/// harnesses last said, with no program run: what the window lists, on its own thread. A wait
/// whose harness has since said signed in is let go. One it has not been asked about lately still
/// waits, and so does one that cannot tell, whose person may still be signing in (#4223).
pub fn waiting(root: &Path) -> Vec<Wait> {
    let now = Instant::now();
    let mut all = WAITS.lock().unwrap_or_else(PoisonError::into_inner);
    all.retain(|w| w.root != root || remembered_at(&w.profile, now) != Some(Standing::SignedIn));
    all.iter().filter(|w| w.root == root).cloned().collect()
}

/// **What `profile`'s harness says now**, asked whatever it said a moment ago: what a watcher
/// does after Sign in.
pub fn look_again(profile: &Profile, look: &dyn Look) -> Standing {
    forget(profile);
    standing_remembered(profile, look)
}

/// **Whether `profile`'s harness says now that it is signed in**: what a watcher asks. Cannot tell
/// is not signed in, as the person may still be signing in (#4223).
pub fn signed_in_now(profile: &Profile, look: &dyn Look) -> bool {
    look_again(profile, look) == Standing::SignedIn
}

/// `profile` is signed in on this device: its waits go, in every project. The projects whose
/// wait went, whose windows have an Ask to stop drawing (#4205).
pub fn let_go_everywhere(profile: &Profile) -> Vec<PathBuf> {
    let mut went = Vec::new();
    WAITS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .retain(|w| {
            let goes = w.profile.name == profile.name && w.profile.env == profile.env;
            if goes {
                went.push(w.root.clone());
            }
            !goes
        });
    went
}

/// The person put the wait for `name` in the project at `root` away.
pub fn dismiss(root: &Path, name: &str) {
    WAITS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .retain(|w| !(w.root == root && w.profile.name == name));
}

/// The person left the sign-in of `name` in the project at `root`: its wait goes, if it was
/// raised before `seen`, when the shell was last seen open. One raised since is a start refused
/// after they left, which says the profile waits in the Inbox (#4203).
pub fn let_go_older(root: &Path, name: &str, seen: Instant) {
    WAITS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .retain(|w| !(w.root == root && w.profile.name == name && w.raised < seen));
}

/// **What a login is held to once it has been heard**: a check made once, on the first
/// thing the login prints, before any of it is said or anything is passed to it. A cluster
/// runner's sign-in reaches its pod by name, through `kubectl exec`; its pin reads the uid of the
/// pod of that name again, after the exec has reached it, and holds it to the uid read right
/// before ([`crate::pools::cluster_sign_in`]). Pods of one name never share a uid, so the same
/// uid on both sides of the exec's connection proves it reached the pod judged. A refusal ends
/// the login, with nothing it printed said and nothing passed to it.
#[derive(Clone)]
pub struct Pin(std::sync::Arc<dyn Fn() -> Result<(), String> + Send + Sync>);

impl Pin {
    pub fn new(check: impl Fn() -> Result<(), String> + Send + Sync + 'static) -> Pin {
        Pin(std::sync::Arc::new(check))
    }

    /// Whether the login still reaches what it was pinned to: `Err` with why, in words.
    pub fn holds(&self) -> Result<(), String> {
        (self.0)()
    }
}

impl std::fmt::Debug for Pin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Pin")
    }
}

/// Two pins are one where they are the same check.
impl PartialEq for Pin {
    fn eq(&self, other: &Pin) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for Pin {}

/// A harness's own sign-in, ready to run in a terminal the person drives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Login {
    /// The program, found where a chat's is.
    pub program: String,
    /// Its own sign-in words.
    pub args: Vec<String>,
    /// The profile's folder variables, set over the terminal's own environment.
    pub env: Vec<(String, String)>,
    /// Variables of the terminal's own environment taken away before it runs (`env -u`).
    pub cleared: Vec<String>,
    /// What it is held to once heard, where it reaches its runner by a name alone ([`Pin`]):
    /// only what reads its output can hold it, so it is never typed into a shell.
    pub pin: Option<Pin>,
}

/// Why a login held to a [`Pin`] is never typed as a line: a shell shows what it prints before
/// anything could check it.
pub const PINNED_IS_NOT_TYPED: &str = "this sign-in is checked as it starts, which a line typed \
     into a shell cannot be, so purlis types no line for it. Run purlis profile sign-in with \
     --pool in your own terminal instead.";

/// The `env` a typed line runs through, by its path, so no `env` earlier on the shell's `PATH`
/// is the one that runs.
pub const ENV: &str = "/usr/bin/env";

impl Login {
    /// **The one line a shell runs it by**: `/usr/bin/env [-u VAR]… VAR=<folder> … <program>
    /// <words>`, each word
    /// quoted for the shell, and a line break. `env` sets the folders in every shell a person
    /// may have. A word with a control character, a quote or a backslash in it is refused, so
    /// every shell reads each word as one, and nothing typed can break the line in two. None is
    /// typed on Windows, whose shells have no `env`.
    pub fn line(&self) -> Result<String, String> {
        self.line_on(crate::sandbox::Os::this())
    }

    /// [`Self::line`] on `os`.
    pub fn line_on(&self, os: crate::sandbox::Os) -> Result<String, String> {
        if os == crate::sandbox::Os::Windows {
            return Err(format!(
                "purlis types no sign-in into a shell on Windows yet. Sign in with {} {} in \
                 your own terminal, with the profile's folder set.",
                self.program,
                self.args.join(" ")
            ));
        }
        if self.pin.is_some() {
            return Err(PINNED_IS_NOT_TYPED.to_owned());
        }
        let mut words = vec![ENV.to_owned()];
        for name in &self.cleared {
            words.extend(["-u".to_owned(), name.clone()]);
        }
        words.extend(self.env.iter().map(|(n, v)| format!("{n}={v}")));
        words.push(self.program.clone());
        words.extend(self.args.iter().cloned());
        typed(&words)
    }
}

/// **`words` as one line a shell runs**, each quoted for the shell, and a line break. A word with
/// a control character, a quote or a backslash in it is refused, so every shell reads each word as
/// one, and nothing typed can break the line in two.
fn typed(words: &[String]) -> Result<String, String> {
    if let Some(bad) = words
        .iter()
        .find(|w| w.chars().any(|c| c.is_control() || c == '\'' || c == '\\'))
    {
        return Err(format!(
            "{} has a control character, a quote or a backslash in it, so purlis types no \
             sign-in with it. Run purlis profile sign-in in your own terminal instead.",
            crate::shown::short(bad)
        ));
    }
    let quoted: Vec<String> = words
        .iter()
        .map(|w| crate::shellseg::shell_quote(w))
        .collect();
    Ok(format!("{}\n", quoted.join(" ")))
}

/// **The line Open in terminal types to sign `name` in on pool `pool`'s runner**: this machine's
/// own `purlis` at `binary`, which checks the pool as the window does each time it runs, a line
/// run again from a shell's history too, and then runs the runner's own sign-in in that terminal
/// (`purlis profile sign-in --pool --in-terminal`), to `provider`'s plan where one is named, by
/// the harness's device-code flow with `device`. Nothing of the runner is on the line. None is
/// typed on Windows, whose shells purlis types no sign-in into.
pub fn pool_line(
    binary: &str,
    name: &str,
    pool: &str,
    provider: Option<&str>,
    device: bool,
    os: crate::sandbox::Os,
) -> Result<String, String> {
    if os == crate::sandbox::Os::Windows {
        return Err(format!(
            "purlis types no sign-in into a shell on Windows yet. Run purlis profile sign-in \
             {name} --pool {pool} --in-terminal in your own terminal."
        ));
    }
    let mut words: Vec<String> = [
        binary,
        "profile",
        "sign-in",
        name,
        "--pool",
        pool,
        IN_TERMINAL,
    ]
    .iter()
    .map(|word| (*word).to_owned())
    .collect();
    if let Some(provider) = provider {
        words.extend(["--provider".to_owned(), provider.to_owned()]);
    }
    if device {
        words.extend(["--way".to_owned(), "device".to_owned()]);
    }
    typed(&words)
}

/// The flag that has `purlis profile sign-in --pool` run the runner's own sign-in in the terminal
/// it runs in, for the person to drive.
pub const IN_TERMINAL: &str = "--in-terminal";

/// The sign-in of `profile`, with `program` as its program, to `provider` where its harness
/// serves several: one of [`providers`], and none for a harness that serves one; by `way` where
/// one is asked for.
fn login_for(
    profile: &Profile,
    program: &str,
    provider: Option<&str>,
    way: Way,
) -> Result<Login, String> {
    let Some(flow) = flow(&profile.kind) else {
        return Err(format!(
            "purlis cannot sign the profile '{}' in: it runs no harness purlis ships.",
            crate::shown::short(&profile.name)
        ));
    };
    let mut args: Vec<String> = flow.login.iter().map(|w| (*w).to_owned()).collect();
    match (providers(&profile.kind), provider) {
        ([], None) => {}
        ([], Some(_)) => {
            return Err(format!(
                "{} signs in to its own plan alone, so no provider is named.",
                profile.kind
            ));
        }
        (plans, Some(id)) if plans.iter().any(|p| p.provider == id) => {
            args.extend([flow.provider_flag.to_owned(), id.to_owned()]);
        }
        (plans, _) => {
            let named: Vec<String> = plans
                .iter()
                .map(|p| format!("{} ({})", p.title, p.provider))
                .collect();
            return Err(format!(
                "{} signs a plan in to the provider you choose: {}. A Claude plan is never \
                 signed in through it.",
                profile.kind,
                named.join(" or ")
            ));
        }
    }
    // The words are the plan's they name; another plan of the same harness has none.
    let of_this_plan = flow.ways_of.is_none_or(|plan| provider == Some(plan));
    match way {
        Way::Asked => {}
        Way::Device if !of_this_plan || flow.device.is_empty() => {
            return Err(format!(
                "{} has no such sign-in for this plan, so nothing was signed in.",
                profile.kind
            ));
        }
        Way::Device => args.extend(flow.device.iter().map(|w| (*w).to_owned())),
        // A plan with no browser flow of its own runs its default, which purlis drives as it is
        // (opencode's Copilot, #4045).
        Way::Browser if of_this_plan => {
            args.extend(flow.browser.iter().map(|w| (*w).to_owned()));
        }
        Way::Browser => {}
    }
    Ok(Login {
        program: program.to_owned(),
        args,
        env: profile.env.clone(),
        cleared: Vec::new(),
        pin: None,
    })
}

/// **The sign-in of `record`**, one of this machine's profiles: its harness's own, in its
/// folder, run by `pinned` where this machine installed the version it is pinned to (a runner's,
/// [`super::installs::on_this_runner`], #4007), else by the harness found on `PATH`. Refused for
/// a folder adopted in place, which is signed in by the person's own sign-in, and for a profile
/// whose harness purlis cannot find.
pub fn login_of(
    record: &MachineProfile,
    provider: Option<&str>,
    pinned: Option<&Path>,
) -> Result<Login, String> {
    login_by(record, provider, pinned, Way::Asked)
}

/// [`login_of`], by `way` (#4044).
pub fn login_by(
    record: &MachineProfile,
    provider: Option<&str>,
    pinned: Option<&Path>,
    way: Way,
) -> Result<Login, String> {
    let (profile, program) = harness_of(record, pinned)?;
    login_for(&profile, &program, provider, way)
}

/// The profile of `record` and the program its harness runs by, as [`login_of`] finds them.
fn harness_of(record: &MachineProfile, pinned: Option<&Path>) -> Result<(Profile, String), String> {
    let name = crate::shown::short(&record.name);
    if record.adopted.is_some() && record.kept_for.is_none() {
        return Err(format!(
            "'{name}' is {}'s own folder on {}, signed in by its own sign-in, so purlis has \
             nothing to sign in.",
            record.title,
            super::this_device()
        ));
    }
    let profile = profile_of(record)
        .filter(|profile| flow(&profile.kind).is_some())
        .ok_or_else(|| {
            format!("purlis cannot sign the profile '{name}' in: it runs no harness purlis ships.")
        })?;
    let program = match pinned {
        Some(program) => program.display().to_string(),
        None => {
            let home = crate::profiles::home().unwrap_or_default();
            let argv = crate::profiles::expanded_command(&profile, &home);
            crate::programs::resolve_argv(&argv)
                .map_err(|gone| format!("{} Nothing was signed in.", gone.said()))?
                .into_iter()
                .next()
                .ok_or_else(|| format!("the profile '{name}' names no program."))?
        }
    };
    Ok((profile, program))
}

/// **The sign-out of `record`**, one of this machine's profiles (#4043): its harness's own, as
/// [`login_of`]'s, in its folder. Refused for a folder adopted in place and, but `in_a_terminal`,
/// for a harness whose sign-out asks in its own terminal.
pub fn logout_of(
    record: &MachineProfile,
    pinned: Option<&Path>,
    in_a_terminal: bool,
) -> Result<Login, String> {
    let name = crate::shown::short(&record.name);
    let (profile, program) = harness_of(record, pinned)?;
    let words = flow(&profile.kind)
        .and_then(|flow| {
            flow.logout
                .or_else(|| flow.logout_asks.filter(|_| in_a_terminal))
        })
        .ok_or_else(|| {
            format!(
                "{} signs '{name}' out only in its own terminal, so purlis signed nothing out.",
                record.title
            )
        })?;
    Ok(Login {
        program,
        args: words.iter().map(|w| (*w).to_owned()).collect(),
        env: profile.env.clone(),
        cleared: Vec::new(),
        pin: None,
    })
}

/// Forgets what the harness of `record`, one of this machine's profiles, said of it, so it is
/// asked again: what Sign in does, in the window and on the command line.
pub fn forget_of(record: &MachineProfile) {
    if let Some(profile) = profile_of(record) {
        forget(&profile);
    }
}

/// **The profile a chat on `record` starts on**: the one purlis made, or, for a runner's own
/// default folder kept for its desktop's adopted one (#2049), the runner's built-in, which
/// reaches that folder with no variable set. `None` for any other folder adopted in place.
pub fn profile_of(record: &MachineProfile) -> Option<Profile> {
    if record.adopted.is_none() {
        return crate::profiles::of_record(record);
    }
    record.kept_for.as_ref()?;
    crate::profiles::builtins()
        .into_iter()
        .find(|builtin| builtin.name == record.name && builtin.kind == record.harness)
}

/// Whether `record`, one of this machine's profiles, is signed in, as its harness says: what
/// the window and `purlis profile sign-in --check` say. `None` for a folder adopted in place,
/// which is signed in by the person's own sign-in and never asked.
pub fn standing_of(record: &MachineProfile, look: &dyn Look) -> Option<Standing> {
    asked_of(record, look).map(|profile| standing_remembered(&profile, look))
}

/// **The profile whether `record` is signed in is asked of, through `look`**: [`profile_of`],
/// its program the pinned version `look` installed for it where it has one (#4007).
pub(super) fn asked_of(record: &MachineProfile, look: &dyn Look) -> Option<Profile> {
    let mut profile = profile_of(record)?;
    if let Some(program) = look.pinned_program(record) {
        let program = program.display().to_string();
        match profile.command.first_mut() {
            Some(first) => *first = program,
            None => profile.command.push(program),
        }
    }
    Some(profile)
}

pub mod callback;
pub mod driven;
#[cfg(unix)]
pub mod held;
pub mod terminal;
mod usable;
pub mod waiting;

#[cfg(test)]
mod tests;
