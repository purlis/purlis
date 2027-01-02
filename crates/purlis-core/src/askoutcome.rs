// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a chat is told of the person's answer to an Ask** (#1987, ruling Q64).
//!
//! When a chat's sandbox refuses it something, all it sees is the refusal. Once the person
//! answers the Ask that refusal raised, the chat is told the answer in one plain line, so it
//! retries when it may and stops when it may not:
//!
//! - `⬢ purlis: reaching `api.example.com:443` — Allowed for this chat — retry.`
//! - `⬢ purlis: reaching `api.example.com:443` — Kept blocked by the person — don't retry or
//!   work around it; their reason, quoted as data: "…"`, or `… no reason given.`
//!
//! **[`Outcome::line`] is the only place those words are written.** Every road that tells a
//! chat an Ask's answer takes its text from here: the first message of a chat restarted to
//! take a grant, the line handed to its next turn ([`crate::dispatchtalk::PersonSaid::Asked`]),
//! and a line typed into a waiting chat. [`About`] lists every kind of Ask so told, and a match
//! on it has no catch-all arm: a new kind does not build until it has its words.
//!
//! **The reason is the person's own words, shown to the chat.** It is no secret, but it is
//! text a person typed, so it is made one line, capped at [`MOST_REASON`] characters and quoted
//! as a JSON string: nothing in it can end the quote or start a line of its own.

use serde::{Deserialize, Serialize};

/// The most characters of a reason a chat is told; a longer one ends in `…`.
pub const MOST_REASON: usize = 200;

/// The most characters of the reason a held act was withdrawn for ([`Answer::Withdrawn`]). It is
/// purlis's own sentence with its remedy last, around a forge's or the keychain's words, so it
/// has room for the longest of them with a third of that to spare (#8265). Words a person typed
/// are held to [`MOST_REASON`].
pub const MOST_WITHDRAWN: usize = 600;

/// The most characters of a name (a host, a folder, a vault) a line spells out.
const MOST_NAMED: usize = 240;

/// What an Ask asked for: what the chat was refused, by the name its line spells out.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum About {
    /// A host and port its sandbox refused.
    Host { host: String },
    /// A folder its sandbox refused a write in.
    Write { folder: String },
    /// A local socket its sandbox refused.
    Socket { socket: String },
    /// A system service its sandbox refused.
    Service { service: String },
    /// A service on this Mac, by its one loopback port, its sandbox refused (qw384).
    Port { port: String },
    /// Listening on one port of this Mac's loopback, its sandbox refused (#2019).
    Listen { port: String },
    /// A vault its persona may not use.
    Vault { vault: String },
    /// A browser for the chat (#2013): the first browser tool it called asked the person what
    /// its browser may reach. `open_web` is what an Allow let it reach (none for Keep off).
    Browser { open_web: Option<bool> },
    /// The chat's ask that the person take over its browser `browser` (#2015), by the name the
    /// chat knows it by: a page that needs a person, a CAPTCHA, a second factor.
    TakeOver { browser: String },
    /// A site new to the project, `host:port`, that the chat's browser held back what it would
    /// have opened, sent or typed there for (#2018). An Allow is for the browser alone.
    BrowserSite { site: String },
    /// The chat's browser logins filled on pool `pool`'s runner, where its browser runs (#2050):
    /// an Allow is for chats of its persona, while the pool stays as it is.
    PoolLogin { pool: String },
    /// A browser login the chat suggested (#4595): an Allow is for this login, on the site the
    /// person confirmed.
    BrowserLogin { login: String },
    /// A key a brokered run of the chat's found missing from vault `vault`, which the person
    /// was asked for (#5068, ADR 0109). Names only, never a value.
    Secret { vault: String, key: String },
    /// A program its persona does not declare, which a brokered run of the chat's asked the
    /// person to allow with vault `vault` (ADR 0112). Names only, never a value.
    Run { program: String, vault: String },
    /// A permission its harness's hook asked the person for, which timed out before they
    /// answered (#6007): `asked` is the ask's one line, as its row said it, credentials masked.
    Permission { asked: String },
    /// A forge act the chat's route held for the person's press (ADR 0128 D8, #7691): ask `ask`,
    /// of `act` (a held act's own word, `CI-file push`), in `repo`, naming `named` (its branch,
    /// tag or source), as the window's row draws it. Also the ask purlis lost in a restart before
    /// anyone answered it ([`Answer::LostInRestart`], #8265), read back from a file.
    HeldAct {
        ask: u64,
        act: String,
        repo: String,
        named: String,
    },
    /// **The chat's push to branch `branch` of `repo`, a branch it had no record of** (ADR 0128,
    /// amended 2026-11-23, #10516): the ask Let this chat push it. An Allow records the chat as
    /// the branch's owner, so it may push it from then on.
    BranchPush { repo: String, branch: String },
    /// **The push of branch `branch` of `repo` that task `task` asked for** (#10507), as its asking
    /// chat is told of it: the ask was lost with the chat that raised it.
    TaskBranchPush {
        task: String,
        repo: String,
        branch: String,
    },
    /// **The project's kept push asks, in the file at `path`** (#10507): told to every open chat
    /// where a launch could not read it.
    PushAsks { path: String },
    /// **The chat's merge the merge hold held** (#9463, #9920): request `number` of `repo`. Its
    /// chat is told what became of it: the person's press merged it, queued it, or merged it
    /// other than as asked; the forge refused it; it was asked again or put away, a conflict
    /// with its base included ([`Answer::Conflicts`], #9845); or the merge queue it went into
    /// merged it or let it go.
    Merge { repo: String, number: u64 },
    /// **A merge that went without the person** (#10664): request `number` of `repo`, as the chat
    /// that merged it and the chat that pushed its head are told the merge queue let it go. Nobody
    /// was asked.
    CarriedMerge { repo: String, number: u64 },
    /// **A branch another chat gave this one** (#10674). Nobody was asked. `by` is what the chat that
    /// gave it is called, where purlis knows.
    GivenBranch { branch: String, by: Option<String> },
}

impl About {
    /// The Ask a sandbox grant of `what` answers.
    pub fn of(what: &crate::sandbox::grant::What) -> Self {
        use crate::sandbox::grant::What;
        match what {
            What::Host(host) => Self::Host {
                host: host.to_string(),
            },
            What::Write(folder) => Self::Write {
                folder: folder.display().to_string(),
            },
            What::Socket(socket) => Self::Socket {
                socket: socket.display().to_string(),
            },
            What::Service(service) => Self::Service {
                service: service.clone(),
            },
            What::Port(port) => Self::Port {
                port: port.to_string(),
            },
            What::Listen(port) => Self::Listen {
                port: port.to_string(),
            },
        }
    }

    /// The words the line names it by.
    fn named(&self) -> String {
        match self {
            Self::Host { host } => format!("reaching {}", code(host)),
            Self::Write { folder } => format!("writing in {}", code(folder)),
            Self::Socket { socket } => format!("connecting to the local socket {}", code(socket)),
            Self::Service { service } => {
                format!("reaching the system service {}", code(service))
            }
            Self::Port { port } => {
                format!(
                    "connecting to the service on this Mac at port {}",
                    code(port)
                )
            }
            // How to start it, and where its browser opens it.
            Self::Listen { port } => format!(
                "running a server on port {} ({})",
                code(port),
                port.parse::<u16>()
                    .map_or_else(|_| String::new(), crate::sandbox::localport::listen_said)
            ),
            Self::Vault { vault } => format!("using vault {}", code(vault)),
            Self::BrowserSite { site } => {
                format!("its browser going to and sending to {}", code(site))
            }
            Self::Browser { open_web: None } => "using a browser".to_owned(),
            Self::Browser {
                open_web: Some(false),
            } => "using a browser that reaches this project's sites and its dev servers".to_owned(),
            Self::Browser {
                open_web: Some(true),
            } => "using a browser that reaches this project's sites, its dev servers and the \
                  open web"
                .to_owned(),
            Self::BrowserLogin { login } => {
                format!("browser login {}", code(login))
            }
            Self::Secret { vault, key } => format!("secret {}", code(&format!("{vault}/{key}"))),
            Self::Permission { asked } => format!("your permission request {}", code(asked)),
            Self::Run { program, vault } => {
                format!("running {} with vault {}", code(program), code(vault))
            }
            Self::PoolLogin { pool } => {
                format!(
                    "purlis filling your browser logins on pool {}'s runner",
                    code(pool)
                )
            }
            Self::TakeOver { browser } => {
                format!(
                    "your ask that the person take over browser {}",
                    code(browser)
                )
            }
            Self::HeldAct {
                ask,
                act,
                repo,
                named,
            } => format!(
                "your held {} of {} in {} (Ask {ask})",
                held_act_word(act),
                code(named),
                code(repo)
            ),
            Self::BranchPush { repo, branch } => {
                format!("pushing to branch {} in {}", code(branch), code(repo))
            }
            Self::TaskBranchPush { task, repo, branch } => format!(
                "task {} pushing to branch {} in {}",
                code(task),
                code(branch),
                code(repo)
            ),
            Self::PushAsks { path } => {
                format!("the asks to let chats push, kept in {}", code(path))
            }
            Self::Merge { repo, number } => {
                format!("your held merge of request {number} of {}", code(repo))
            }
            Self::CarriedMerge { repo, number } => format!("Request {number} of {}", code(repo)),
            Self::GivenBranch { branch, .. } => format!("Branch {}", code(branch)),
        }
    }
}

/// Who an Allow holds for, as the chat is told it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "scope")]
pub enum Scope {
    /// This chat's next run alone: the restart that takes it.
    Once,
    /// This run of this chat alone, taken live with nothing restarting ([`Scope::live`]).
    ThisRun,
    /// This chat, while it is open.
    Chat,
    /// Every chat of this project on this machine.
    You,
    /// Every chat of every project on this machine.
    Machine,
    /// Everyone in the project: committed.
    Project,
    /// Every chat opened as `persona`, in this project on this machine.
    Persona { persona: String },
}

impl Scope {
    /// The scope a sandbox grant at `level` holds for.
    pub fn of(level: crate::sandbox::grant::Level) -> Self {
        use crate::sandbox::grant::Level;
        match level {
            Level::Once => Self::Once,
            Level::Chat => Self::Chat,
            Level::You => Self::You,
            Level::Machine => Self::Machine,
            Level::Project => Self::Project,
        }
    }

    /// The scope a grant at `level` holds for where the chat takes it live, with nothing
    /// restarting: once is this run, not the next one.
    pub fn live(level: crate::sandbox::grant::Level) -> Self {
        match Self::of(level) {
            Self::Once => Self::ThisRun,
            scope => scope,
        }
    }

    fn said(&self) -> String {
        match self {
            Self::Once => "once, for this chat's next run".to_owned(),
            Self::ThisRun => "once, for this run of this chat".to_owned(),
            Self::Chat => "for this chat".to_owned(),
            Self::You => "for every chat of this project on this machine".to_owned(),
            Self::Machine => "for every chat of every project on this machine".to_owned(),
            Self::Project => "for everyone in the project".to_owned(),
            Self::Persona { persona } => format!(
                "for chats opened as {} in this project on this machine",
                code(persona)
            ),
        }
    }
}

/// What the person answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "answer")]
pub enum Answer {
    /// Allowed, for `scope`: the chat may retry.
    Allowed { scope: Scope },
    /// **The ask was lost when purlis restarted** (#8265): it waited in the app's memory, nobody
    /// answered it, and nothing was done. Asking again raises it again.
    LostInRestart,
    /// **The ask was lost with the chat that raised it** (#10507), which ended, or did not come
    /// back when purlis restarted, before anyone answered it: told to its asking chat.
    LostWithItsChat,
    /// **What was kept could not be read when purlis started** (#10507), so the asks in it are
    /// lost, and what the person kept blocked is forgotten.
    NotRead,
    /// Kept blocked, with the reason they gave, if any ([`reason`]): the chat may not retry.
    KeptBlocked { reason: Option<String> },
    /// The person finished in the browser they were asked to take over, and handed it back
    /// (#2015). Nothing of what they did there is told.
    Finished,
    /// The person filled the secret asked for (#5068): the command that waited on it may run
    /// again. Never the value.
    Filled,
    /// The person declined the secret asked for (#5068): this chat is not asked about it again.
    Declined,
    /// The person filled what a run lacked and allowed it, for `scope` (#5242): the chat may
    /// retry.
    FilledAndAllowed { scope: Scope },
    /// The person filled what a run lacked and did not allow its program (#5242): the values
    /// are stored, and the chat may not retry.
    FilledNotAllowed,
    /// **Nobody answered in time** (the person's ruling of 2026-11-07): an Ask no call waited on
    /// went after as long as a waiting call waits. Nothing was allowed, and the chat may ask
    /// again.
    NotAnswered,
    /// **Answered after its request timed out** (#6007): the harness had already given up on
    /// its hook, so the answer waits for the chat's same request, which it answers at once.
    AnsweredLate { allowed: bool },
    /// **Kept blocked for this chat, on a vault its persona already holds** (#5801, ADR 0112,
    /// amended 2026-11-08): Keep blocked holds no run on a vault its persona may use, so the
    /// chat is told the person's wish and that purlis does not enforce it.
    KeptBlockedButHeld {
        persona: String,
        by: HeldBy,
        /// The reason the person gave, if any ([`reason`]).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    /// **A held act the person approved, done** with their sign-in (#7691). For a push, the
    /// forge's branch is now the one commit purlis made on its base.
    Done { pushed: bool },
    /// **A held act the person approved, which failed for good** (#7691), in these words: the ask
    /// has ended.
    Failed { why: String },
    /// **A held push the person approved whose outcome is not known** (#7691): the forge gave no
    /// clear answer to moving the branch, in these words, and the ask has ended.
    Unknown { why: String },
    /// **A held push withdrawn because its branch is behind `base`** (#7691, #7697): nothing was
    /// pushed, and the remedy is to merge it in and push again.
    Behind { base: String },
    /// **A held act withdrawn before it was done**, because what it was read from no longer
    /// holds, in these words (#7691).
    Withdrawn { why: String },
    /// **A held merge the person pressed, which merged into `base`, not into `asked`** (#9463):
    /// its base was changed just before the merge.
    MergedInto { base: String, asked: String },
    /// **A held merge the person pressed, which merged, but whose base could not be read after**
    /// (#9463), in these words: whether it merged into `asked` is not known.
    MergedUnconfirmed { asked: String, why: String },
    /// **A held merge merged into `base`, as asked** (#9920): by the person's press, or by the
    /// merge queue the press put it in (`by_queue`). `commit` is the merge commit, where the
    /// forge said it.
    Merged {
        base: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        commit: Option<String>,
        #[serde(default)]
        by_queue: bool,
    },
    /// **A held merge the person's press put in `base`'s merge queue or train** (#9920), at
    /// `position` where the forge named its place there (#9949): the chat is told again if
    /// purlis sees it merge or leave while the chat is open, a relaunch between included (#9957).
    Queued {
        base: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        position: Option<u32>,
    },
    /// **A held merge that left `base`'s merge queue or train without merging** (#9920), and was
    /// `closed` too where it was.
    LeftQueue { base: String, closed: bool },
    /// **A merge that went without the person left the merge queue without merging** (#10664), at
    /// `head`. `vouched`: it went on a chat's vouch. `again`: it is open at that head still.
    LetGoByTheQueue {
        head: String,
        vouched: bool,
        again: bool,
    },
    /// **A merge that went without the person was said not ready while it is in the merge queue**
    /// (#10670), at `head`.
    SaidNotReady { head: String },
    /// The branch is this chat's to push, from commit `at` (#10674).
    Given { at: String },
    /// **A held merge purlis no longer watches in `base`'s merge queue or train** (#9920): the
    /// person pressed Stop waiting, as the forge did not say where it stood, so the chat is told
    /// nothing more of it.
    NoLongerWatched { base: String },
    /// **A held merge the person pressed, which the forge refused**, in its words (#9920): the
    /// ask still waits.
    Refused { why: String },
    /// **A held merge the person pressed, whose merge or enqueue the forge did not confirm**
    /// (#9949), in its words: it may have merged or queued it, and the ask still waits.
    Unconfirmed { why: String },
    /// **A held merge the person pressed, which merged nothing because what they were shown no
    /// longer holds** (#9920), in purlis's words: the person is asked again.
    AskedAgain { why: String },
    /// **A held merge put away, with nothing merged** (#9920).
    PutAway { by: PutAwayBy },
    /// **A held merge the person pressed, which the forge says conflicts with `base`** (#9845):
    /// nothing was merged or queued, the ask was put away, and the remedy is to merge the base
    /// in, push, and ask again at the new head.
    Conflicts { base: String },
}

/// **What put a held merge away** (#9920).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PutAwayBy {
    /// The person pressed Don't merge.
    Person,
    /// A push moved the head past the one the chat pinned (#9070).
    Push,
    /// The forge has the request in its merge queue already (#9038).
    AlreadyQueued,
    /// The forge has the request merged already (#9038).
    AlreadyMerged,
    /// The request was closed on the forge without merging (#9920).
    AlreadyClosed,
}

/// How a persona already holds a vault (#5801).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeldBy {
    /// You let it use the vault on this machine: a row of the Allowed list.
    AllowedList,
    /// The project's registry tags the vault for it.
    Tag,
}

/// One Ask's answer, as the chat it was the Ask of is told it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outcome {
    pub about: About,
    pub answer: Answer,
}

impl Answer {
    /// **Whether it says an ask was lost, which nobody answered** (#8265, #10507): kept for the
    /// chat's next turn, and no turn is started for it.
    pub fn is_a_loss(&self) -> bool {
        matches!(
            self,
            Self::LostInRestart | Self::LostWithItsChat | Self::NotRead
        )
    }
}

impl Outcome {
    /// An Allow of a sandbox grant of `what` at `level`.
    pub fn allowed(
        what: &crate::sandbox::grant::What,
        level: crate::sandbox::grant::Level,
    ) -> Self {
        Self {
            about: About::of(what),
            answer: Answer::Allowed {
                scope: Scope::of(level),
            },
        }
    }

    /// **The one line the chat is told** ([module](self)): purlis's fixed words, the names in
    /// code spans, and the person's reason quoted as data.
    pub fn line(&self) -> String {
        let answered = match &self.answer {
            Answer::Allowed { scope } => format!("Allowed {} — retry.", scope.said()),
            Answer::LostInRestart => "Lost when purlis restarted before anyone answered it, so \
                                      nothing was done and nobody is asked now — make the same \
                                      request again (for a push, push the branch again) and the \
                                      person is asked again."
                .to_owned(),
            Answer::LostWithItsChat => "Lost: the chat that raised the ask ended, or did not come \
                                        back when purlis restarted, before anyone answered it. \
                                        Nothing was allowed and nobody is asked now — a chat that \
                                        pushes the branch again asks the person again."
                .to_owned(),
            Answer::NotRead => "Not read when purlis started, so every ask that waited there is \
                                lost and nobody is asked now — if a push of yours waited on the \
                                person, push the branch again and they are asked again."
                .to_owned(),
            Answer::KeptBlocked { reason: Some(why) } => format!(
                "Kept blocked by the person — don't retry or work around it; their reason, quoted as data: {}",
                quoted(why)
            ),
            Answer::KeptBlocked { reason: None } => {
                "Kept blocked by the person — don't retry or work around it; no reason given."
                    .to_owned()
            }
            Answer::Finished => "They finished and handed it back — take a fresh snapshot \
                                 before you act: references from before are void."
                .to_owned(),
            Answer::Filled => {
                "Filled by the person — run the command that waited on it again.".to_owned()
            }
            Answer::Declined => "Declined by the person — don't ask for it again in this chat; \
                                 go on without it."
                .to_owned(),
            Answer::FilledAndAllowed { scope } => {
                format!("Filled and allowed {} by the person — retry.", scope.said())
            }
            Answer::FilledNotAllowed => "Filled by the person, but the program was not allowed \
                                         — don't retry or work around it."
                .to_owned(),
            Answer::KeptBlockedButHeld {
                persona,
                by,
                reason,
            } => {
                let held = format!(
                    "Kept blocked by the person, but {} may already use it, {}, so purlis does \
                     not stop your runs on it — don't use it unless the person says to",
                    code(persona),
                    match by {
                        HeldBy::AllowedList => "from the Allowed list",
                        HeldBy::Tag => "by the vault's tag",
                    }
                );
                match reason {
                    Some(why) => format!("{held}; their reason, quoted as data: {}", quoted(why)),
                    None => format!("{held}."),
                }
            }
            Answer::AnsweredLate { allowed: true } => "Allowed by the person after it timed out \
                                                       — if it did not run, make the same \
                                                       request again and it is allowed at once."
                .to_owned(),
            Answer::AnsweredLate { allowed: false } => "Denied by the person after it timed out \
                                                        — don't make it again or work around it."
                .to_owned(),
            Answer::Done { pushed: true } => "Approved and pushed by the person, as one commit \
                                               on its base — fetch the branch before you push \
                                               to it again."
                .to_owned(),
            Answer::Done { pushed: false } => {
                "Approved and done by the person — don't ask for it again.".to_owned()
            }
            Answer::Failed { why } => format!(
                "Approved by the person, but it failed and the ask ended; the reason, quoted as \
                 data: {} — tell the person, or push again once it is resolved.",
                quoted(why)
            ),
            Answer::Unknown { why } => format!(
                "Approved by the person, but the forge gave no clear answer to moving the branch, \
                 so whether it was pushed is not known, and the ask ended; the forge's words, \
                 quoted as data: {} — fetch the branch and check whether it has one new commit \
                 on its base with your changes; if it has not, push again.",
                quoted(why)
            ),
            Answer::Behind { base } => format!(
                "Withdrawn, so nothing was pushed: {} — run `purlis worktree update --merge`, \
                 then push again.",
                crate::heldact::behind_why(&code(base))
            ),
            Answer::Withdrawn { why } => format!(
                "Withdrawn, so nothing was done; the reason, quoted as data: {} — ask again once \
                 it no longer holds.",
                quoted_within(why, MOST_WITHDRAWN)
            ),
            Answer::MergedInto { base, asked } => format!(
                "Merged by the person's press, but into {}, not {} as they were asked: its base \
                 was changed just before the merge. Tell the person; don't revert or merge \
                 anything yourself.",
                code(base),
                code(asked)
            ),
            Answer::MergedUnconfirmed { asked, why } => format!(
                "Merged by the person's press, but purlis could not confirm it merged into {}: \
                 the forge's words, quoted as data: {} — don't take it as merged into {}; tell \
                 the person, who checks the branch on the forge.",
                code(asked),
                quoted_within(why, MOST_WITHDRAWN),
                code(asked)
            ),
            Answer::Merged {
                base,
                commit,
                by_queue,
            } => {
                let by = if *by_queue {
                    "its merge queue"
                } else {
                    "the person's press"
                };
                match commit {
                    Some(commit) => format!(
                        "Merged into {} by {by}, as merge commit {} — fetch {} before you build \
                         on it.",
                        code(base),
                        code(commit),
                        code(base)
                    ),
                    None => format!(
                        "Merged into {} by {by}; purlis could not read its merge commit — fetch \
                         {} to find it before you build on it.",
                        code(base),
                        code(base)
                    ),
                }
            }
            Answer::Queued { base, position } => format!(
                "Put in {}'s merge queue by the person's press, {}so it merges in its turn — \
                 don't merge it or push to its branch meanwhile; purlis tells you if it sees it \
                 merge or leave the queue while this chat is open.",
                code(base),
                position.map_or_else(String::new, |at| format!("at place {at}, "))
            ),
            Answer::LeftQueue { base, closed } => format!(
                "{} {}'s merge queue without merging, so nothing was merged — tell the person; \
                 don't merge it another way.",
                if *closed { "Closed, and left" } else { "Left" },
                code(base)
            ),
            Answer::LetGoByTheQueue {
                head,
                vouched,
                again,
            } => crate::forge::mergeending::let_go_said(head, *vouched, *again),
            Answer::SaidNotReady { head } => crate::forge::mergeending::said_not_ready(head),
            Answer::Given { at } => format!("Given to this chat at {}.", code(at)),
            Answer::NoLongerWatched { base } => format!(
                "No longer watched in {}'s merge queue: the person stopped waiting for the forge \
                 to say where it stands, so purlis tells you nothing more of it — check on the \
                 forge whether it merged before you build on it; don't merge it another way.",
                code(base)
            ),
            Answer::Refused { why } => format!(
                "Pressed by the person, but the forge did not merge it; its words, quoted as \
                 data: {} — the ask still waits for the person; don't merge it another way.",
                quoted_within(why, MOST_WITHDRAWN)
            ),
            Answer::Unconfirmed { why } => format!(
                "Pressed by the person, but the forge did not say whether it merged or queued \
                 it; its words, quoted as data: {} — the ask still waits for the person, who \
                 checks the request on the forge; don't merge it another way.",
                quoted_within(why, MOST_WITHDRAWN)
            ),
            Answer::AskedAgain { why } => format!(
                "Not merged by the person's press; the reason, quoted as data: {} — the person \
                 is asked again; don't merge it another way.",
                quoted_within(why, MOST_WITHDRAWN)
            ),
            Answer::PutAway { by } => match by {
                PutAwayBy::Person => "Put away by the person's Don't merge, so nothing was \
                                      merged — don't merge or queue it another way."
                    .to_owned(),
                PutAwayBy::Push => "Put away because a push moved its head past the one you \
                                    pinned, so nothing was merged — review the new head, then \
                                    ask again pinned to it."
                    .to_owned(),
                PutAwayBy::AlreadyQueued => "Put away: the forge has it in a merge queue \
                                             already, so nothing was done — purlis tells you if \
                                             it sees it merge or leave the queue while this \
                                             chat is open."
                    .to_owned(),
                PutAwayBy::AlreadyClosed => "Put away: the request was closed on the forge \
                                             without merging, so nothing was merged — tell the \
                                             person; don't reopen or merge it another way."
                    .to_owned(),
                PutAwayBy::AlreadyMerged => "Put away: the forge has it merged already, so \
                                             nothing was done — fetch its base before you \
                                             build on it."
                    .to_owned(),
            },
            Answer::Conflicts { base } => format!(
                "Put away, so nothing was merged or queued: the person pressed it, and the forge \
                 says the request conflicts with its base {}, which it refuses to land — run \
                 `purlis worktree update --merge` to merge {} into its branch, push, then ask \
                 again at the new head.",
                code(base),
                code(base)
            ),
            Answer::NotAnswered => "Nobody answered in time, so nothing was allowed and the ask \
                                    went — tell the person what needs it, or ask again when \
                                    they're back."
                .to_owned(),
        };
        // Sentences of their own, not an Ask's answer.
        if let (About::GivenBranch { branch, by }, Answer::Given { at }) =
            (&self.about, &self.answer)
        {
            let told = crate::forge::branchgive::receiver_told(by.as_deref(), branch, at);
            return format!("⬢ purlis: {told}");
        }
        let joined = match self.about {
            About::CarriedMerge { .. } => " ",
            _ => " — ",
        };
        format!("⬢ purlis: {}{joined}{answered}", self.about.named())
    }
}

/// **The reason the person typed, as it is kept**: `None` for none, or for nothing but space.
/// Its whitespace runs are one space each, so it is one line, and it is cut to
/// [`MOST_REASON`] characters with `…` after.
pub fn reason(typed: Option<&str>) -> Option<String> {
    let words: Vec<&str> = typed?.split_whitespace().collect();
    if words.is_empty() {
        return None;
    }
    Some(crate::shown::one_line(&words.join(" "), MOST_REASON))
}

/// `why` quoted as a JSON string: nothing in it ends the quote.
fn quoted(why: &str) -> String {
    quoted_within(why, MOST_REASON)
}

/// [`quoted`], one line cut at `most` characters.
fn quoted_within(why: &str, most: usize) -> String {
    let words: Vec<&str> = why.split_whitespace().collect();
    let kept = crate::shown::one_line(&words.join(" "), most);
    serde_json::to_string(&kept).unwrap_or_else(|_| "\"\"".to_owned())
}

/// **A held act's word, as purlis's sentence says it**: one of the four words a held act is
/// drawn with is said as it is, and anything else (an `act` read back from a file, #8265) only
/// in a code span, so it can never read as purlis's own words.
fn held_act_word(act: &str) -> String {
    match act {
        "tag" | "release" | "CI-file push" | "fork" => act.to_owned(),
        other => code(other),
    }
}

/// `name` in a code span: one line, with no backtick to close the span early.
pub fn code(name: &str) -> String {
    format!(
        "`{}`",
        crate::shown::one_line(&name.replace('`', ""), MOST_NAMED)
    )
}

#[cfg(test)]
mod tests;
