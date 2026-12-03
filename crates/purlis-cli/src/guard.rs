// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! `charter hook pretooluse` — the Bash guard, answered rather than blocked.
//!
//! **This file is the switch M3.1 was built in front of.** Until it existed, `main.rs`'s
//! `is_a_tool_hook` answered every word in the `pretooluse`/`posttooluse` namespace with exit 2
//! — *block* — because refusing a tool call is the only safe thing a program that has checked
//! nothing can do. The eight arms are ported and assembled ([`purlis_core::toolgate`]), and so
//! now is the rest of the tool-hook namespace (`hooks.rs`); `is_a_tool_hook` is left guarding
//! only words charter has not invented yet.
//!
//! # What this does
//!
//! `charter/hooks.py:pretooluse` is its bookkeeping, eight refusals, and one ALLOW, in that
//! order, and so is this:
//!
//! 1. **Bookkeeping** ([`purlis_core::toolhooks::pretooluse_bookkeeping`]), in a plane only:
//!    the heartbeat of the piece the command runs in, and the record-memory cadence reset a
//!    `charter … remember` earns. The Python's guard sighting, turn marker and trace row are
//!    not kept — nothing in charter-app reads them.
//! 2. **The refusals** ([`purlis_core::toolgate::verdict`]): one JSON object on stdout, or
//!    nothing.
//! 3. **The persona tool gate** ([`purlis_core::personagate`]), in a plane only and only when
//!    nothing refused: `allow`, so the harness does not prompt, when the active persona's
//!    `tools:` declares the program. It never denies; the worst it can do is leave the prompt.
//!
//! # Why a denial is exit 0
//!
//! The verdict IS the JSON. A `PreToolUse` hook refuses by printing
//! `permissionDecision: "deny"` and exiting cleanly; exit 2 is the *fallback* for when that
//! print could not be delivered, and every other non-zero status is a non-blocking error the
//! harness logs while the tool call proceeds. So the one direction this must not fail in is a
//! decided denial that never reached stdout, which is charter#438 and is why the write is
//! checked, the stream is flushed inside the check, and a failure there exits 2 with the reason
//! on stderr. A write is not a delivery: `print` to a pipe buffers, and the first version of
//! that fix upstream returned 0 on a real broken pipe.
//!
//! # Where the plane comes from
//!
//! The PROCESS's directory, not the payload's. That is what the Python does — `charter.config`
//! resolves once at import, from `$CHARTER_ROOT` and the interpreter's own cwd — and the two
//! are genuinely different questions: the plane is where charter's files are, and the payload's
//! `cwd` is where the command being judged would run. Both are passed, each to the arms that
//! ask for it.

use std::io::Write;
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use purlis_core::enforcement::Family;
use purlis_core::handoffguard::Caller;
use purlis_core::toolgate::{self, Call, Launched, Plane};
use purlis_core::toolhooks::Answer;

/// What a harness reads as "block" — and, here, only as the fallback for an undelivered
/// denial. `hooks.py:DENY_EXIT`.
const DENY_EXIT: u8 = 2;

/// The plane's facts, owned, because [`Plane`] borrows them.
struct Found {
    root: String,
    forges: Vec<purlis_core::forge::Forge>,
}

/// `charter hook pretooluse` — refuse this tool call, or get out of the way.
///
/// `payload` is the harness's JSON on stdin. A payload that will not parse is `{}`, exactly as
/// `_read_stdin` makes it: every arm is then asked about the empty command and none fires. That
/// is deliberate and is not a fail-open — a guard with no command to judge has nothing to
/// refuse, and refusing anyway would block every tool call on a harness whose payload charter
/// does not understand.
pub fn pretooluse(payload: &str, now: Option<&str>) -> crate::hooks::Answered {
    // Bookkeeping first, as the Python does: a refusal below still means the session was here.
    crate::hooks::with_hook(payload, now, purlis_core::toolhooks::pretooluse_bookkeeping);
    let data: serde_json::Value = serde_json::from_str(payload).unwrap_or(serde_json::Value::Null);
    fn text(at: &serde_json::Value) -> String {
        at.as_str().unwrap_or_default().to_string()
    }

    // Python's `ti.get("command", "") or ""` and `data.get("cwd") or ""`: a null, a number or an
    // absent field are all the empty string, and the arms are still asked.
    let command = text(&data["tool_input"]["command"]);
    let cwd = text(&data["cwd"]);
    SEVERAL_COMMANDS.store(
        is_several_commands(&command),
        std::sync::atomic::Ordering::Relaxed,
    );
    let agent_id = data["agent_id"].as_str().map(str::to_owned);
    let permission_mode = data["permission_mode"].as_str().map(str::to_owned);
    // Which harness this session runs under: A7 reads it to decide whether an `agent_id` on the
    // payload means a sub-agent.
    let harness = purlis_core::hookwire::chat_harness(&purlis_core::envvar::var);

    // `config.ROOT`: `$CHARTER_ROOT`, then the marker walk up from the process's directory,
    // then — when nothing is found — the directory itself, which is what Python falls back to
    // and what makes `STATE_DIR` exist outside a plane.
    let here = std::env::current_dir().unwrap_or_default();
    let root = purlis_core::plane::resolve(&here).unwrap_or(here);
    // `config.STATE_DIR`, which exists with or without a plane: the leak guard is ungated and
    // still needs a `.charter/` to refuse a walk into. `$CHARTER_HOME` overrides it, here as
    // everywhere else.
    let state_dir = purlis_core::plane::state_dir(&root);
    // **`_in_a_plane()` is the MARKER, not a successful resolve** — `config.HAS_CONTROL_PLANE`
    // is `(ROOT / "charter.toml").is_file()` and nothing else. The difference is real and the
    // differential found it: `$CHARTER_ROOT` is taken on trust by `plane::resolve`, so a
    // session pinned at a directory that is not a plane resolved to it happily, and the five
    // gated arms then denied in a directory with no control plane — which is charter#852
    // exactly, reintroduced one level down.
    let found = purlis_core::names::has_manifest(&root).then(|| Found {
        root: root.display().to_string(),
        forges: purlis_core::forge::known_ordered(&root),
    });
    // Where Claude Code loaded its settings: the session's start folder, which a `cd` in the
    // shell does not move (RN-7).
    let session_dir = std::env::var("CLAUDE_PROJECT_DIR").unwrap_or_default();
    // What the app told this chat at its start: whether it was given a sandbox, and the folder
    // it was started in (#1345). A harness the app did not start has neither.
    let chat_dir = std::env::var(purlis_core::sandboxblock::CHAT_DIR_ENV).ok();
    // Whether a person is at the chat, by the fact the app holds for it (R-109): asked only of
    // a line A4 would refuse unattended, and only in a chat the app started, which has a fact.
    let asked_attendance = || attendance_of_this_chat(permission_mode.as_deref());
    let launched = Launched {
        sandboxed: purlis_core::sandbox::chat_is_sandboxed(),
        chat_dir: chat_dir.as_deref(),
        attendance: crate::session::chat_number().map(|_| toolgate::Attending(&asked_attendance)),
    };
    let plane = found.as_ref().map(|found| Plane {
        root: &found.root,
        forges: &found.forges,
        session_dir: &session_dir,
        launched,
    });
    let call = Call {
        command: &command,
        cwd: &cwd,
        state_dir: &state_dir,
        caller: Caller {
            agent_id: agent_id.as_deref(),
            harness: harness.as_deref(),
            permission_mode: permission_mode.as_deref(),
        },
    };
    // How each family of refusals runs for this chat (Q308, Q308a): as its start resolved the
    // project's `[policy]`, made stricter by what the project says now.
    let policy = purlis_core::enforcement::in_force(&root);
    let chat = purlis_core::enforcement::this_chat();
    // A refusal an unaccepted policy causes names it, and this machine's window (ADR 0130 §7).
    let on = purlis_core::enforcement::AcceptedOn::ThisMachine;
    let judged = toolgate::judged_under(&call, plane.as_ref(), &policy, on);
    for logged in &judged.logged {
        if let Some(family) = logged.arm.and_then(toolgate::Arm::family) {
            log_verdict(&root, chat.as_deref(), family, logged);
        }
    }
    if let Some(verdict) = judged.refused {
        return crate::hooks::Answered::of(Answer::Deny(verdict));
    }
    // A chat never changes the policy that governs it (M75-16, spec §2.5): a fixed hold, outside
    // the policy, so no family mode switches it and no host is asked.
    if let Some(found) = &found
        && let Some(held) =
            purlis_core::policy::selfchange::by_command(Path::new(&found.root), &cwd, &command)
    {
        return crate::hooks::Answered::of(Answer::Deny(toolgate::Verdict {
            arm: None,
            reason: purlis_core::policy::selfchange::RULE.to_owned(),
            shape: None,
            denial: held.said(),
            unaccepted: None,
        }));
    }
    // The merge hold (R-114, R-115), judged by the project policy (M75 slice 04): in a chat the
    // app started, the session host decides a merge, and an ask hands its request to the app,
    // which asks the person. After the refusals, and ahead of A4, which leaves a merge the hold
    // stands for to it, attended or not (R-145).
    // A refusal an unaccepted policy causes names it, as every other one does (ADR 0130 §7).
    match judged_merge(&command, &cwd) {
        Some(MergeJudged::Refused(verdict)) => {
            return crate::hooks::Answered::of(Answer::Deny(verdict.caused_by(
                &policy,
                Family::GuardsMerge,
                on,
            )));
        }
        Some(MergeJudged::Logged(verdict)) => {
            log_verdict(&root, chat.as_deref(), Family::GuardsMerge, &verdict)
        }
        None => {}
    }
    // A11: plain git that writes a branch folder another live chat holds, from a chat that runs
    // git itself (#3931). After every refusal, because it is the one that asks the app.
    // **Asked in every mode** (M75-25, #7034): the one-writer mutex is protocol, outside every
    // family mode, and the app's answer is already `guards.git`'s mode applied, by the policy's
    // `guards-git-claimed-folder`, which writes its own would-have-blocked line under `log`.
    if let Some(found) = &found
        && !launched.sandboxed
        && let Some(verdict) = held_branch_folder(Path::new(&found.root), &command, &cwd)
    {
        return crate::hooks::Answered::of(Answer::Deny(verdict.caused_by(
            &policy,
            Family::GuardsGit,
            on,
        )));
    }
    // Nothing refused: a dispatch or a handoff that writes and shares its call with another
    // command was refused above (#3785), and nothing here asks the person.
    // Then the persona tool gate is asked. Its answer is an allow or nothing;
    // one it could not print is simply the ordinary prompt. It reads the command too, so a
    // reading of it nested too deep to read whole is the refusal the guards give (#1355).
    let (allowed, too_deep) = purlis_core::shellseg::too_deep_within(|| {
        crate::hooks::with_hook(payload, now, purlis_core::toolhooks::persona_allow)
    });
    if too_deep {
        return crate::hooks::Answered::of(Answer::Deny(toolgate::too_deep()));
    }
    crate::hooks::Answered::of(allowed.map_or(Answer::Nothing, Answer::Say))
}

/// **One quiet line for a refusal a family under `log` would have made** (Q308): by its arm's id,
/// or, where it has no arm, the id of the hold that made it, and never its sentence, which may
/// quote the command.
fn log_verdict(root: &Path, chat: Option<&str>, family: Family, verdict: &toolgate::Verdict) {
    use purlis_core::enforcement::{RULE_BRANCH_FOLDER, RULE_MERGE_HOLD};
    let rule: &str = match (verdict.arm, family) {
        (Some(arm), _) => arm.id(),
        (None, Family::GuardsMerge) => RULE_MERGE_HOLD,
        (None, _) => RULE_BRANCH_FOLDER,
    };
    let chat = chat.unwrap_or(purlis_core::enforcement::UNKNOWN_CHAT);
    purlis_core::enforcement::record(root, chat, family, rule, None);
}

/// How long the guard waits for the app to say whether this chat is attended (R-109): the app
/// answers from what it holds, so this is the time a slow app may take, inside the Bash hook's
/// [`BASH_BUDGET`].
const ATTENDANCE_IS_ANSWERED_WITHIN: Duration = Duration::from_millis(500);

/// **This chat's attendance fact, as the app holds it** (R-109, T1-18,
/// [`purlis_core::attendance::Fact`]), as it would stand once the app heard what this line's
/// payload says (`permission_mode`). **Unattended unless the app says attended**: no app, an
/// app older than the ask, a refusal and a wait past [`ATTENDANCE_IS_ANSWERED_WITHIN`] all read
/// as unattended, so A4 never takes a chat for attended where its fact may say otherwise.
pub(crate) fn attendance_of_this_chat(
    permission_mode: Option<&str>,
) -> purlis_core::dispatchunattended::Attendance {
    use purlis_core::dispatchunattended::Attendance;
    use purlis_core::hookwire::{Answer, Ask, AttendanceAsk};
    let answer = crate::brokered::asked(
        |chat| {
            Ask::Attendance(AttendanceAsk::read(
                chat,
                permission_mode,
                &purlis_core::envvar::var,
            ))
        },
        ATTENDANCE_IS_ANSWERED_WITHIN,
    );
    match answer {
        Ok(Ok(Answer::Attended { attended: true })) => Attendance::Attended,
        _ => Attendance::Unattended,
    }
}

/// How long the guard waits for the session host to decide a merge: it loads the plane's
/// committed policy and decides, which is a few git reads. **It bounds each read, not the ask**:
/// the ask first reads who is asking (`hookwire::reach`'s `WhoAmI`) and then the decision, each
/// for this long, so a merge decided and then taken spends twice this and twice
/// [`A_MERGE_IS_TAKEN_WITHIN`], inside the Bash hook's [`BASH_BUDGET`]
/// (`a_merge_decided_and_then_taken_fits_the_budget`).
///
/// **A silence this long is an `EAGAIN`, not a bug in the read**: the socket's read timeout
/// expires as `WouldBlock` (os error 11 on Linux, 35 on macOS), and `hookwire::Asking` reports it
/// as "no answer". 700 ms was too tight: a debug build decides in about 170 ms warm and 310 ms
/// for the first load on an idle machine, and a CI runner that is also running the other tests
/// is several times slower. 1.25 s is four times the cold figure.
const A_MERGE_IS_DECIDED_WITHIN: Duration = Duration::from_millis(1_250);

/// What the policy left of a merge.
enum MergeJudged {
    /// Refused to the chat: held for the person, denied, or not decided.
    Refused(toolgate::Verdict),
    /// Let through under a mode that logs what it would have refused.
    Logged(toolgate::Verdict),
}

/// **A merge, judged by the project policy** (M75 slice 04, spec §6): the session host decides
/// it ([`purlis_core::hookwire::Ask::Decide`]) and the outcome after the mode is enforced: an
/// ask holds it for the person ([`held_merge`]), a deny refuses it naming the rules, an allow
/// lets it run, and one the mode let through is logged. `None` for a command that merges
/// nothing, and one the policy lets run.
///
/// **No host is a refusal**: a chat inside a plane whose host cannot be asked, or does not
/// answer, is refused, and never decides here (§6). Asked only of a chat the app started: a
/// process it did not start is judged by where it is ([`judged_without_a_chat`], slice 07b).
fn judged_merge(command: &str, cwd: &str) -> Option<MergeJudged> {
    use purlis_core::hookwire::{Ask, DecideAsk};
    use purlis_core::mergehold;
    use purlis_core::policy::decide::Outcome;
    // A relative path in the line is read against the payload's directory (#7195).
    let held = purlis_core::floorguard::in_directory(cwd, || mergehold::held(command))?;
    let (action, kind, id) = mergehold::policy_request(&held);
    let asked = crate::brokered::asked(
        |chat| {
            Ask::Decide(DecideAsk {
                chat,
                action: action.to_owned(),
                kind: kind.to_owned(),
                id,
                tool: "Bash".to_owned(),
                cwd: Some(cwd.to_owned()),
            })
        },
        A_MERGE_IS_DECIDED_WITHIN,
    );
    let decision = match decided(asked, &held, command, cwd) {
        Ok(decision) => decision,
        Err(judged) => return judged,
    };
    match decision.after_mode {
        Outcome::Allow if decision.would_have_blocked() => {
            Some(MergeJudged::Logged(toolgate::Verdict {
                arm: None,
                reason: mergehold::REASON.to_owned(),
                shape: None,
                denial: mergehold::held_by(&decision),
                unaccepted: None,
            }))
        }
        Outcome::Allow => None,
        Outcome::Deny => Some(refused(
            mergehold::REASON_DENIED,
            mergehold::denied(&decision),
        )),
        Outcome::Ask => Some(MergeJudged::Refused(held_merge(
            &held, command, cwd, &decision,
        ))),
    }
}

/// A merge refused to the chat, for `reason`, in the words of `denial`.
fn refused(reason: &str, denial: String) -> MergeJudged {
    MergeJudged::Refused(toolgate::Verdict {
        arm: None,
        reason: reason.to_owned(),
        shape: None,
        denial,
        unaccepted: None,
    })
}

/// **What the host's answer to a merge's ask leaves**: its decision, or the refusal to the
/// chat (`Err(Some(..))`) of every answer that is not one, which fails closed. A read that
/// timed out (`WouldBlock`, `EAGAIN`) is no answer and so a refusal; so is a socket that
/// failed. A process that is no chat's is judged by where it is ([`judged_without_a_chat`]).
fn decided(
    asked: Result<std::io::Result<purlis_core::hookwire::Answer>, crate::brokered::NotTaken>,
    held: &purlis_core::mergehold::Held,
    command: &str,
    cwd: &str,
) -> Result<Box<purlis_core::policy::decide::Decision>, Option<MergeJudged>> {
    use purlis_core::hookwire::{Answer, UNKNOWN_LINE};
    use purlis_core::mergehold;
    match asked {
        Ok(Ok(Answer::Decided(decision))) => Ok(decision),
        // An app of another build could not read the ask: refused in the words that say so and
        // name what to do (#6960), never decided here.
        Ok(Ok(Answer::No { why })) if why == UNKNOWN_LINE => {
            // The hook is the app's own binary, so it is the newer one: a bundle replaced under
            // the running app (#7177). Another hook is a plugin of another build.
            let app = if is_the_apps_own_binary() {
                mergehold::AppSaid::OlderApp
            } else {
                mergehold::AppSaid::OtherBuild
            };
            Err(Some(refused(
                mergehold::reason(held, &app),
                mergehold::refusal(held, &app),
            )))
        }
        Ok(Ok(Answer::No { why })) => Err(Some(refused(
            mergehold::REASON_UNDECIDED,
            mergehold::undecided(&why),
        ))),
        Ok(Ok(_)) => Err(Some(refused(
            mergehold::REASON_UNDECIDED,
            mergehold::undecided("the app answered something else"),
        ))),
        Ok(Err(e)) => Err(Some(refused(
            mergehold::REASON_UNDECIDED,
            mergehold::undecided(&format!("no answer: {e}")),
        ))),
        // Whether this is a chat's is the app's to say, by its ancestry, as well as its
        // environment's (#6995): a process that is no chat's is judged by where it is (07b).
        Err(crate::brokered::NotTaken::NotAChat) => Err(judged_without_a_chat(held, command, cwd)),
        Err(_) => Err(Some(refused(
            mergehold::REASON_UNDECIDED,
            mergehold::undecided("no session host answered"),
        ))),
    }
}

/// **A merge asked by a process the app did not start** (M75-07b, spec §6; #7012): where the
/// process is decides who judges it ([`purlis_core::policy::locality`]). Outside every plane, or in
/// a plane found only on disk, the shipped default under `strict` decides here, in this process.
/// Inside an anchored plane (the registry's, or the app's list of them, which a process without
/// the seal key can read), its host is the one to ask, and a process the app did not start has no
/// host to ask: it is refused, never judged by the local default.
///
/// **What the command reaches is read word by word** ([`locality::reach_of`]): a folder or repo
/// the shell would expand is refused, never taken as outside. An empty `cwd` is the process's own
/// folder, as `root` is.
///
/// An ask is the person's own to answer in their terminal, so it runs **if the harness prompts**:
/// a harness in a bypass mode, or one whose allow list covers the command, runs it with no ask at
/// all, and this guard does not know which. A deny is refused. The seal gap of a plane found only
/// on disk is said on stderr, and in a refusal's words. **Ancestry is not implemented in the
/// hook:** whether the process runs under a chat the app started is the app's to say by its
/// ancestry (see [`judged_merge`]); a descendant of a chat never gets here, so it is not read.
///
/// **A reach that cannot be read fails closed** (review round 3): where [`locality::reach_of`]
/// cannot say where the merge goes (a merge inside `sh -c`, `eval`, a substitution or `xargs`, a
/// repo that cannot be named, a `gh api` call), the process is refused whenever any plane is
/// anchored on this machine, and judged by its own folder only where none is. **What the merge
/// floor does not see, this does not either, and that is a limit it had before:** a script file
/// the command runs, a function or alias an rc file defines, and `python -c` or another
/// interpreter's string are not followed by the floor, so a merge spelled there is neither held
/// nor reached.
fn judged_without_a_chat(
    held: &purlis_core::mergehold::Held,
    command: &str,
    cwd: &str,
) -> Option<MergeJudged> {
    use purlis_core::mergehold;
    use purlis_core::policy::decide::Outcome;
    use purlis_core::policy::locality::{self, Judged, Whereabouts};
    let refused = |reason: &str, denial: String| {
        Some(MergeJudged::Refused(toolgate::Verdict {
            arm: None,
            reason: reason.to_owned(),
            shape: None,
            denial,
            unaccepted: None,
        }))
    };
    let (action, kind, id) = mergehold::policy_request(held);
    let cwd_path = if cwd.is_empty() {
        std::env::current_dir().unwrap_or_default()
    } else {
        std::path::PathBuf::from(cwd)
    };
    let reach = match locality::reach_of(command, &cwd_path, &|name| {
        std::env::var(name).ok().filter(|value| !value.is_empty())
    }) {
        Ok(reach) => reach,
        // Where the reach cannot be read, it may be a plane's: refused wherever an anchored plane
        // exists on this machine. With none, there is no plane for it to reach, and the process
        // is judged by its own folder.
        Err(_) if purlis_core::secrets::answers::anchored_roots().is_empty() => {
            locality::Reach::default()
        }
        Err(why) => {
            return refused(
                mergehold::REASON_UNDECIDED,
                mergehold::undecided(&format!(
                    "this process is no chat the app started, and where it acts cannot be read \
                     from its command ({why}). Run the merge from the plane's own folder"
                )),
            );
        }
    };
    let whereabouts = Whereabouts {
        cwd: &cwd_path,
        targets: &reach.targets,
        repos: &reach.repos,
        ancestry: &[],
    };
    let request = locality::process_request(action, (kind, &id));
    let mut gap = None;
    let decision = match locality::judge(&whereabouts, &request) {
        Judged::Locally(decision) => decision,
        Judged::FoundPlane {
            decision,
            gap: said,
        } => {
            gap = Some(said);
            decision
        }
        Judged::AskTheHost { .. } => {
            return refused(
                mergehold::REASON_UNDECIDED,
                mergehold::undecided(
                    "this process runs in a plane but is no chat the app started, so there is \
                     no session host to ask",
                ),
            );
        }
    };
    match decision.after_mode {
        Outcome::Allow => say_the_gap(gap),
        Outcome::Deny => {
            let mut denial = mergehold::denied(&decision);
            if let Some(said) = gap {
                denial = format!("{denial} {said}");
            }
            return refused(mergehold::REASON_DENIED, denial);
        }
        // The default holds a merge for the person. The harness's own prompt asks them (A4's
        // ground) **if it prompts**: a bypass mode or an allow-listed command runs without
        // asking. No window of purlis's is asked, and a deny above is refused all the same.
        Outcome::Ask => say_the_gap(gap),
    }
    None
}

/// The seal gap of a plane found only on disk, on stderr: a run is let through, and the person
/// reads what nothing they answered for it can have changed.
fn say_the_gap(gap: Option<&str>) {
    if let Some(said) = gap {
        let _ = writeln!(std::io::stderr(), "purlis: {said}");
    }
}

/// How long the guard waits for the app to take a held merge: the app reads the request from
/// the forge before it answers, within [`purlis_core::mergehold::THE_FORGE_IS_READ_WITHIN`], so
/// the chat is told the person is asked only where an ask waits (Q239). Like
/// [`A_MERGE_IS_DECIDED_WITHIN`] it bounds each read, so twice it is inside the Bash hook's
/// [`BASH_BUDGET`].
const A_MERGE_IS_TAKEN_WITHIN: Duration = Duration::from_millis(1_000);

/// **The merge hold** (R-114, R-115, [`purlis_core::mergehold`]): the refusal of `held`, run in
/// `cwd` by a chat the app started, which the project policy's `decision` holds for the person.
/// The refusal ends naming the rule that holds it, with its level and owner.
///
/// **No answer lets the merge through**: where no app takes the hand-over, the chat is refused
/// all the same. **It is a hold only where the app confirms it holds the ask**
/// ([`Answer::MergeHeld`], Q239); any other answer, or none, is refused with a block's reason,
/// which the event log records.
fn held_merge(
    held: &purlis_core::mergehold::Held,
    command: &str,
    cwd: &str,
    decision: &purlis_core::policy::decide::Decision,
) -> toolgate::Verdict {
    use purlis_core::hookwire::{Answer, Ask, MergeAsk, NOTHING_ANSWERS, UNKNOWN_LINE};
    use purlis_core::mergehold::{self, AppSaid, Held};
    let answer = match held {
        Held::Request(request) => {
            // From here until the app answers, a hook that runs out of time is a merge waiting
            // for the person, and says so (#7542).
            waiting_on_a_merge(Some(mergehold::waiting(request)));
            let asked = crate::brokered::asked(
                |chat| {
                    Ask::Merge(MergeAsk {
                        chat,
                        request: request.clone(),
                        cwd: cwd.to_owned(),
                    })
                },
                A_MERGE_IS_TAKEN_WITHIN,
            );
            waiting_on_a_merge(None);
            asked.ok().and_then(Result::ok)
        }
        Held::Unreadable | Held::Land | Held::AutoMerge => None,
    };
    let app = match &answer {
        Some(Answer::MergeHeld { said }) => AppSaid::Held(said),
        // An app of another build could not read the hand-over: no refusal of its own (#6960).
        // The hook is the app's own binary, so it is the newer one: a bundle replaced under the
        // running app (#7177). Another hook is a plugin of another build.
        Some(Answer::No { why }) if why == UNKNOWN_LINE && is_the_apps_own_binary() => {
            AppSaid::OlderApp
        }
        Some(Answer::No { why }) if why == UNKNOWN_LINE => AppSaid::OtherBuild,
        Some(Answer::No { why }) if why != NOTHING_ANSWERS => AppSaid::Refused(why),
        _ => AppSaid::Unheard,
    };
    toolgate::Verdict {
        // No arm of the gate: the hold is its own rule, after the gate's.
        arm: None,
        reason: mergehold::reason(held, &app).to_owned(),
        shape: None,
        denial: format!(
            "{} {}",
            purlis_core::floorguard::in_directory(cwd, || mergehold::refusal_for(
                command, held, &app
            )),
            mergehold::held_by(decision)
        ),
        unaccepted: None,
    }
}

/// Whether this hook is the program the app hands its chats as their hook binary
/// ([`purlis_core::plugin::BINARY_ENV`]), by its real path.
fn is_the_apps_own_binary() -> bool {
    let (Some(named), Ok(own)) = (
        purlis_core::envvar::var_os(purlis_core::plugin::BINARY_ENV),
        std::env::current_exe(),
    ) else {
        return false;
    };
    match (std::fs::canonicalize(named), std::fs::canonicalize(own)) {
        (Ok(named), Ok(own)) => named == own,
        _ => false,
    }
}

/// How long the guard waits, in all, for the app to judge a line's branch folder claims
/// (#3931): each is a check and one appended line, and the whole wait stays well inside the
/// Bash hook's [`BASH_BUDGET`], whatever the arms before it took.
const CLAIMS_ARE_ANSWERED_WITHIN: Duration = Duration::from_millis(900);

/// **The one-writer guard on a chat's plain git** (#3931): the refusal of `command`, run in
/// `cwd` in the project at `root` by a chat that runs git itself, where any git on the line
/// commits, updates or pushes in a branch folder another live chat holds
/// ([`purlis_core::piececlaim`]), in the brokered refusal's words; or `None`.
///
/// Asked only of a chat the app started, as the app names it by the asker's ancestry or the
/// environment says (#6995): the person's own terminal runs no hook, and a harness they start
/// themselves is theirs. The app judges each write's claim against the chats it has, and the
/// chat takes a folder no live chat holds.
///
/// **The app's silence lets the call through** (the review of #4129). This guards against
/// accidents and is not a wall: where the app is older than the ask, or does not answer within
/// [`CLAIMS_ARE_ANSWERED_WITHIN`], the git runs. A stale claim of a chat that has ended can then
/// never stop another, and a slow app can never cost the hook its budget. **No app at all, or
/// something that is not the app, refuses it** (#6995): a chat's process cannot unset or
/// replace the app to have its git judged by no one.
fn held_branch_folder(root: &Path, command: &str, cwd: &str) -> Option<toolgate::Verdict> {
    use purlis_core::hookwire::{ClaimAct, GitWork};
    let ends = Instant::now() + CLAIMS_ARE_ANSWERED_WITHIN;
    let mut asked = Vec::new();
    let writes = purlis_core::branchgit::branch_write(command, cwd, &root.display().to_string());
    // Whether this is a chat's is the app's to say, by its ancestry, as well as its
    // environment's (#6995), asked only of a line that writes a branch at all.
    if (writes.unplaced.is_none() && writes.found.is_empty()) || !crate::brokered::in_a_chat() {
        return None;
    }
    // A git that may write a branch where the line cannot be followed: with no sandbox behind
    // it, it is refused with the shape that places it, where the project has a branch folder
    // it could be in. Before any wait on the app, so no wait lets it through.
    if let Some(sub) = writes.unplaced
        && purlis_core::branchgit::any_branch_folder(root)
    {
        return Some(toolgate::Verdict {
            arm: None,
            reason: purlis_core::piececlaim::REASON.to_owned(),
            denial: purlis_core::branchgit::unplaced_said(&sub),
            shape: Some(sub),
            unaccepted: None,
        });
    }
    let read = LineFacts::of(command);
    for write in writes.found {
        let Some(at) = purlis_core::worktree::locate(root, &write.folder) else {
            continue;
        };
        let Some(act) = ClaimAct::of(write.what) else {
            continue;
        };
        // One ask per folder and act: two commits in one folder on one line ask once.
        if asked.contains(&(at.clone(), act)) {
            continue;
        }
        asked.push((at.clone(), act));
        let left = ends.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return None;
        }
        let work = GitWork::WorktreeClaim {
            repo: at.repo.clone(),
            piece: at.piece.clone(),
            act,
            amend: read.amend,
            skip_hooks: read.skip_hooks,
        };
        // Refused where the app says another live chat holds the folder, and where no app, or
        // something that is not the app, answers for this chat (#6995); any other answer, a
        // `No` of the app's included, lets the git run, as the app's silence does.
        let forwarded = crate::gitask::forwarded(&at.workspace, work, left);
        if let crate::gitask::Forwarded::Refused(why) = &forwarded
            && why.starts_with(purlis_core::hookwire::reach::NO_APP_ANSWERED)
        {
            return Some(toolgate::Verdict {
                arm: None,
                reason: purlis_core::piececlaim::REASON.to_owned(),
                shape: Some(write.sub),
                denial: why.clone(),
                unaccepted: None,
            });
        }
        // Refused, too, where purlis is removing the folder (A2.3, R-128), in the chat's words.
        if let crate::gitask::Forwarded::Said { code, lines } = forwarded
            && (code == purlis_core::hookwire::CLAIM_HELD
                || code == purlis_core::hookwire::BEING_REMOVED)
        {
            use purlis_core::repocmd::Say;
            let why: Vec<String> = lines
                .iter()
                .map(|line| match line {
                    Say::Info(s) | Say::Done(s) | Say::Warn(s) | Say::Fail(s) | Say::Plain(s) => {
                        s.to_string()
                    }
                    Say::Out(s) => s.clone(),
                })
                .collect();
            let reason = if code == purlis_core::hookwire::BEING_REMOVED {
                purlis_core::piececlaim::BEING_REMOVED_REASON
            } else {
                purlis_core::piececlaim::REASON
            };
            return Some(toolgate::Verdict {
                arm: None,
                reason: reason.to_owned(),
                shape: Some(write.sub),
                denial: why.join(" "),
                unaccepted: None,
            });
        }
    }
    None
}

/// **What a claim ask tells the app of its line** (M75-25, #7034): whether any word of it asks for
/// an amend or skips git's hooks, the act's `context.amend` and `context.skip-hooks`.
///
/// - **Words as the shell cuts them** ([`shell_words`]): at blanks and at the shell's own
///   separators (`;`, `&`, `|`, `(`, `)`, `<`, `>`), so `--amend;`, `--amend&&…`,
///   `(git commit --amend)` and `--no-verify|cat` each hold the option, and with their quotes and
///   backslashes taken out, so `--am"end"` and `--no-verif\y` are the options they spell.
/// - **Git's own spellings**: an option by any prefix that names it alone (`--am` is `--amend`,
///   `--no-v` is `--no-verify`), a cluster of short flags that holds `n` (`-n`, `-anm`) as
///   `--no-verify`, and any word naming `core.hooksPath` (in any case: `-c core.hooksPath=…`,
///   `--config-env`, a `GIT_CONFIG_*` setting) as skipping the hooks.
/// - **A word the shell fills in** (`$…`, `` `…` ``, `$'…'`) could be any of these, so a line that
///   holds one says both facts are true.
///
/// Read of the whole line, so a word of another command on it counts too: where it errs it says
/// more than the git does, never less. One pass over the line.
///
/// **These two facts are the chat's own word**: the chat's hook process reads them, and a chat
/// that sends its claim on the hook socket itself can say anything. A rule may refuse on them,
/// and nothing is allowed because of them: no shipped rule permits on `amend` or `skip-hooks`.
struct LineFacts {
    amend: bool,
    skip_hooks: bool,
}

impl LineFacts {
    fn of(command: &str) -> Self {
        let names = |word: &str, option: &str, shortest: usize| {
            word.len() >= shortest && option.starts_with(word)
        };
        let mut read = Self {
            amend: false,
            skip_hooks: false,
        };
        for word in shell_words(command) {
            if word.filled {
                return Self {
                    amend: true,
                    skip_hooks: true,
                };
            }
            let hooks_path = word.text.to_ascii_lowercase().contains("core.hookspath");
            let text = word.text.split('=').next().unwrap_or_default();
            read.amend |= names(text, "--amend", "--am".len());
            read.skip_hooks |= hooks_path
                || names(text, "--no-verify", "--no-v".len())
                || (text.starts_with('-') && !text.starts_with("--") && text.contains('n'));
        }
        read
    }
}

/// One word of a shell line, as [`shell_words`] cuts it.
struct ShellWord {
    /// Its text, its quotes and backslashes taken out.
    text: String,
    /// The shell fills some of it in (`$`, a backquote), so its text is not what git is given.
    filled: bool,
}

/// **A shell line's words**, cut at blanks and at the shell's separators outside quotes, each
/// with its quotes and backslashes taken out. Not a shell parser: enough to never read less of an
/// option than the shell hands git. One pass.
fn shell_words(line: &str) -> Vec<ShellWord> {
    #[derive(Clone, Copy, PartialEq)]
    enum Quote {
        None,
        Single,
        Double,
    }
    let mut words = Vec::new();
    let mut word = ShellWord {
        text: String::new(),
        filled: false,
    };
    let mut started = false;
    let mut quote = Quote::None;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Quote::Single, '\'') | (Quote::Double, '"') => quote = Quote::None,
            (Quote::Single, c) => word.text.push(c),
            (Quote::None | Quote::Double, '\\') => {
                started = true;
                word.text.extend(chars.next().filter(|next| *next != '\n'));
            }
            (Quote::None | Quote::Double, '$' | '`') => {
                started = true;
                word.filled = true;
                word.text.push(c);
            }
            (Quote::Double, c) => word.text.push(c),
            (Quote::None, '\'') => {
                started = true;
                quote = Quote::Single;
            }
            (Quote::None, '"') => {
                started = true;
                quote = Quote::Double;
            }
            (Quote::None, c) if c.is_whitespace() || ";&|()<>".contains(c) => {
                if std::mem::take(&mut started) {
                    words.push(std::mem::replace(
                        &mut word,
                        ShellWord {
                            text: String::new(),
                            filled: false,
                        },
                    ));
                }
            }
            (Quote::None, c) => {
                started = true;
                word.text.push(c);
            }
        }
    }
    if started {
        words.push(word);
    }
    words
}

/// The stack the guards run on: far more than any of them needs.
///
/// A stack overflow is not a panic: it aborts the process before any hook can answer, and a
/// guard that dies without answering is an allow. Each guard bounds how deep it reads (the
/// floor's `MAX_DEPTH`), and this is the backstop beneath them all. Only the pages a guard
/// touches are ever committed, so the reservation costs nothing a person could notice.
const GUARD_STACK: usize = 256 * 1024 * 1024;

/// The time every `PreToolUse` hook but the Bash one decides within, from the moment it starts:
/// reading the payload, then every guard and gate it runs (#1355). The Bash hook has [`BASH_BUDGET`].
///
/// A harness gives a hook a timeout of its own, and whether the tool call runs when it passes is
/// the harness's choice: Codex and Claude Code run it (see `docs/hooks.md` → When a hook runs
/// out of time). So purlis never lets a harness time a guard out. It decides inside this budget,
/// and a decision not made in time is a refusal. Two seconds, well inside the smallest
/// `PreToolUse` timeout purlis registers (`the_budget_is_well_inside_every_harness_timeout`),
/// and far more than an ordinary command takes. The caps in front of the guards
/// ([`purlis_core::guardcaps`]) bound how slow a command inside them can be, and purlis-core's
/// `the_whole_verdict_at_the_largest_and_deepest_command_stays_well_inside_the_budget` holds
/// the slowest shapes known under this; the budget is the backstop for one nobody has found.
///
/// It starts in `hook`, not when the process does: the time to start the process is outside it
/// (`docs/hooks.md` → When a hook runs out of time).
pub(crate) const BUDGET: Duration = Duration::from_secs(2);

/// The Bash hook's own budget, the only hook that merges and so the only one that waits on the
/// session host for a decision: a merge asks it to decide (who is asking, then the decision, each
/// within [`A_MERGE_IS_DECIDED_WITHIN`]) and, where the policy holds it, to take the hold (the
/// same two reads, each within [`A_MERGE_IS_TAKEN_WITHIN`]). That is typically 2 x 1.25 s + 2 x 1.0 s =
/// 4.5 s of waiting (more sockets knocked at means more reads, and running out still refuses),
/// and this is five seconds: half of the Bash hook's ten-second timeout
/// (`only_the_bash_hook_has_the_bash_budget`). The Read, Edit and dispatch
/// hooks keep [`BUDGET`], inside their five seconds.
pub(crate) const BASH_BUDGET: Duration = Duration::from_secs(5);

/// What sets the budget in milliseconds instead, in a debug build, for the tests that reach it.
#[cfg(debug_assertions)]
const BUDGET_ON_PURPOSE_ENV: &str = "PURLIS_TEST_GUARD_DEADLINE_MS";

/// Set in a debug build, the judging thread stalls before it judges: the tests' way to reach
/// the budget on every hook word without a command crafted for each.
#[cfg(debug_assertions)]
const STALLS_ON_PURPOSE_ENV: &str = "PURLIS_TEST_GUARD_STALLS";

/// The panic payload that says the hook ran out of its budget, rather than that it crashed.
const UNANSWERED: &str = "the guard did not answer in time";

/// One hook's budget, started when the hook is.
pub(crate) struct Budget {
    ends: Instant,
}

impl Budget {
    /// The budget of the `PreToolUse` hook `word` names, from now: [`BASH_BUDGET`] for the Bash
    /// hook, [`BUDGET`] for the rest.
    pub(crate) fn start(word: &str) -> Self {
        Self {
            ends: Instant::now() + budget(word),
        }
    }

    /// What is left of it.
    pub(crate) fn left(&self) -> Duration {
        self.ends.saturating_duration_since(Instant::now())
    }
}

fn budget(word: &str) -> Duration {
    #[cfg(debug_assertions)]
    if let Some(ms) = std::env::var(BUDGET_ON_PURPOSE_ENV)
        .ok()
        .and_then(|ms| ms.parse().ok())
    {
        return Duration::from_millis(ms);
    }
    if word == crate::GUARDED_TOOL_HOOK {
        BASH_BUDGET
    } else {
        BUDGET
    }
}

/// What the hook knows, for the sentence it ends with if it runs out of time: the process-wide
/// facts the panic hook reads, because the thread that ran out of time is not the one holding them.
static MERGE_WAIT: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
static SEVERAL_COMMANDS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Records that the hook is waiting for the app to take a merge, with the sentence to refuse
/// with if its time runs out first; `None` once the app has answered.
fn waiting_on_a_merge(refusal: Option<String>) {
    if let Ok(mut wait) = MERGE_WAIT.lock() {
        *wait = refusal;
    }
}

/// Whether `command` is more than one program call: a list, a pipeline, a substitution or a
/// redirection. Only the advice a timeout gives depends on it, never a verdict.
fn is_several_commands(command: &str) -> bool {
    command.contains([';', '&', '|', '\n', '`', '<', '>', '(', ')'])
}

/// **The sentence of a hook that ran out of time** (#6962, #7542): a merge waiting for the person
/// is held, not slow, so it says so and never advises a retry or a split. Other lines blame the
/// time limit, and advise splitting only a line that is several commands.
fn out_of_time_said() -> String {
    if let Ok(wait) = MERGE_WAIT.try_lock()
        && let Some(refusal) = wait.as_ref()
    {
        return format!("purlis guard: {refusal}");
    }
    let advice = if SEVERAL_COMMANDS.load(std::sync::atomic::Ordering::Relaxed) {
        "Try it again; if it runs out of time again, run its commands one at a time."
    } else {
        "Try it again when the machine is less busy: this is one command, so there is nothing to \
         split."
    };
    format!(
        "purlis guard: this tool call is refused because purlis could not check it in time: \
         the check ran out of its time limit, which a busy machine can cause, and nothing ran. \
         {advice}"
    )
}

/// Whether `payload` is a Bash call of purlis's own `report` command and nothing else: **the one
/// call the guard lets through without asking the host or the network anything**, so a chat can
/// report the fault of the guard itself (#7542). It is strict, and anything it does not read
/// whole fails closed to the full guard: `purlis`, then `report`, then words of plain characters
/// separated by blanks. A quote, `$`, `;`, `&`, `|`, a redirection, a substitution, a glob or a
/// newline is a line that does more, or that purlis cannot read at a glance.
pub(crate) fn is_purlis_report(payload: &str) -> bool {
    let Ok(data) = serde_json::from_str::<serde_json::Value>(payload) else {
        return false;
    };
    let Some(command) = data["tool_input"]["command"].as_str() else {
        return false;
    };
    let plain = |word: &str| {
        !word.is_empty()
            && word
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._/:=@+,-".contains(&b))
    };
    // Exactly one space between words, none before or after: a spelling the consent rule
    // `purlis report *--yes*` (A7b) and a person's own rules read the same way. A report that is
    // filed (`--yes`, `-y`) or that reads a file (`--from-file`, `--stdin`) is not on the fast
    // path: it goes through the whole guard, its consent arms included.
    let words: Vec<&str> = command.split(' ').collect();
    words.len() >= 2
        && words[0] == "purlis"
        && words[1] == "report"
        && words.iter().all(|word| plain(word))
        && !words.iter().any(|word| {
            *word == "-y"
                || word.starts_with("--yes")
                || word.starts_with("--from-file")
                || word.starts_with("--stdin")
        })
}

/// The hook ran out of its budget: refused, by the panic hook ([`refuse_on_a_crash`]), which
/// ends the process with the sentence that says so.
pub(crate) fn out_of_time() -> ! {
    std::panic::panic_any(UNANSWERED)
}

/// Runs `judge` on a thread with [`GUARD_STACK`] of stack, and waits for its answer for what is
/// left of `budget`. A panic on that thread, a thread that cannot start, and an answer that does
/// not come in time are all the panic hook's refusal ([`refuse_on_a_crash`]), which ends the
/// process.
pub(crate) fn decided_within<T: Send>(budget: &Budget, judge: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|scope| {
        let (answer, answered) = std::sync::mpsc::channel();
        let started = std::thread::Builder::new()
            .name("guard".into())
            .stack_size(GUARD_STACK)
            .spawn_scoped(scope, move || {
                #[cfg(debug_assertions)]
                if std::env::var_os(STALLS_ON_PURPOSE_ENV).is_some() {
                    std::thread::sleep(Duration::from_secs(3600));
                }
                let _ = answer.send(judge());
            });
        if let Err(why) = started {
            panic!("the guard's thread did not start: {why}");
        }
        match answered.recv_timeout(budget.left()) {
            Ok(verdict) => verdict,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => out_of_time(),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                panic!("the guard's thread ended without answering")
            }
        }
    })
}

/// From here on, a panic anywhere in this process is a refusal: exit 2, one line on stderr.
///
/// **A crashed guard is otherwise an allow** (#349). A panic exits 101, or in a shipped build
/// (`purlis_core::panicend`) ends in SIGABRT, and a harness reads every non-zero status but
/// 2 as a non-blocking error and runs the tool. `catch_unwind` cannot help where there is no
/// unwinding, but a panic hook runs before the abort does, so the hook answers and exits
/// itself — the abort is never reached. It covers every thread, which is right: under abort a
/// panic on any thread ends the process, and it must end it as a refusal.
///
/// Exit 2 is what Claude Code and Codex both read as "block", handing stderr to the model; they
/// ignore stdout on it, so no JSON is printed. The panic's own message is not said: it can
/// carry what the guard was judging, and the model is owed only why the call did not run.
///
/// Only for a `PreToolUse` word. A crash on a reporting hook must never exit 2, which on `Stop`
/// would keep a session from ending.
pub(crate) fn refuse_on_a_crash(tell_the_host: fn(&str, bool)) {
    // The word this process answers, for the host's event log: the call is refused, and one
    // event says so (FD-9).
    // `args_os`, read before anything is installed: `args` panics on a word that is not
    // UTF-8, and nothing on the way to this hook may panic.
    let word = std::env::args_os()
        .nth(2)
        .map(|word| word.to_string_lossy().into_owned())
        .unwrap_or_default();
    std::panic::set_hook(Box::new(move |info| {
        let at = info
            .location()
            .map(|at| format!(" (at {}:{})", at.file(), at.line()))
            .unwrap_or_default();
        let mut err = std::io::stderr().lock();
        let unanswered = info.payload().downcast_ref::<&str>() == Some(&UNANSWERED);
        if unanswered {
            // The time limit's own words (#6962), or a merge's waiting for the person (#7542).
            let _ = writeln!(err, "{}", out_of_time_said());
        } else {
            let _ = writeln!(
                err,
                "purlis guard: this tool call is refused because the guard crashed{at} before \
                 it could answer, and a guard that could not answer does not allow."
            );
        }
        let _ = err.flush();
        drop(err);
        tell_the_host(&word, unanswered);
        std::process::exit(i32::from(DENY_EXIT));
    }));
}

/// Print the verdict, or fall back to the one status a harness reads as "refused".
///
/// `hooks.py:_deny`. The flush is inside the check on purpose: a `print` to a pipe lands in a
/// userspace buffer and returns cleanly, so without it a broken stdout is discovered at exit,
/// too late for any exit status to mean anything.
pub(crate) fn deny(verdict: &toolgate::Verdict) -> ExitCode {
    let line = verdict.emitted();
    let mut out = std::io::stdout().lock();
    if writeln!(out, "{line}").is_ok() && out.flush().is_ok() {
        return ExitCode::SUCCESS;
    }
    // stderr is what exit 2 hands the model, so the reason still arrives. Best effort: the exit
    // status is the guard, and a second failed stream cannot be allowed to change it.
    let _ = writeln!(std::io::stderr(), "{}", verdict.said());
    let _ = std::io::stderr().flush();
    ExitCode::from(DENY_EXIT)
}

#[cfg(test)]
mod budget_tests {
    use super::*;

    /// The budget of each `PreToolUse` hook, and the bounded wait to tell the app after it, end
    /// well before the harness would time that hook out: the hook always decides, and is never
    /// decided for. **Each hook is held to its own budget**: only the Bash hook (ten seconds)
    /// has [`BASH_BUDGET`], so a Read, Edit or dispatch hook (five seconds) can never be given
    /// the Bash hook's room.
    #[test]
    fn the_budget_is_well_inside_every_harness_timeout() {
        for hook in purlis_core::hookreg::HANDLERS
            .iter()
            .filter(|hook| hook.event == "PreToolUse")
        {
            let harness = Duration::from_secs(u64::from(hook.timeout));
            let budget = budget(hook.name);
            assert!(
                budget * 2 <= harness,
                "{}: {budget:?} of {harness:?}",
                hook.name
            );
            // And with the app frozen: the tool call's line, then the two lines nothing
            // records (the touched file, what the chat is doing), each with its own bound.
            #[cfg(unix)]
            assert!(
                budget + purlis_core::hookwire::A_TOOL_HOOK_TELLS_WITHIN <= harness,
                "{}: {budget:?} and {:?} of {harness:?}",
                hook.name,
                purlis_core::hookwire::A_TOOL_HOOK_TELLS_WITHIN
            );
        }
    }

    /// The hooks that never merge keep the two seconds they had, and only the Bash hook (the one
    /// registered for `Bash`) is given [`BASH_BUDGET`].
    #[test]
    fn only_the_bash_hook_has_the_bash_budget() {
        assert_eq!(BUDGET, Duration::from_secs(2));
        let bash: Vec<_> = purlis_core::hookreg::HANDLERS
            .iter()
            .filter(|hook| hook.event == "PreToolUse" && hook.matcher == Some("Bash"))
            .map(|hook| hook.name)
            .collect();
        assert_eq!(bash, [crate::GUARDED_TOOL_HOOK]);
        let bash_hook = purlis_core::hookreg::find(crate::GUARDED_TOOL_HOOK).expect("registered");
        assert!(BASH_BUDGET * 2 <= Duration::from_secs(u64::from(bash_hook.timeout)));
        assert_eq!(budget(crate::GUARDED_TOOL_HOOK), BASH_BUDGET);
        assert_eq!(budget("pretooluse-read"), BUDGET);
        assert_eq!(budget("pretooluse-edit"), BUDGET);
        assert_eq!(budget("pretooluse-dispatch"), BUDGET);
    }

    /// M75-04 round 2: a merge asks the app twice, to decide it and then to take it, and each ask
    /// first reads who is asking, so four reads in all, each bounded on its own. All four end
    /// inside the Bash hook's [`BASH_BUDGET`] with room left for the arms before them. The second
    /// ask outlasts the app's read of the forge, or a hold it raised would be reported as unheard.
    #[test]
    fn a_merge_decided_and_then_taken_fits_the_budget() {
        let slack = Duration::from_millis(250);
        let reads = 2 * A_MERGE_IS_DECIDED_WITHIN + 2 * A_MERGE_IS_TAKEN_WITHIN;
        assert!(
            reads + slack <= BASH_BUDGET,
            "{reads:?} of {BASH_BUDGET:?}: {A_MERGE_IS_DECIDED_WITHIN:?} and {A_MERGE_IS_TAKEN_WITHIN:?}, each twice"
        );
        assert!(
            A_MERGE_IS_TAKEN_WITHIN > purlis_core::mergehold::THE_FORGE_IS_READ_WITHIN,
            "the app reads the forge for {:?}",
            purlis_core::mergehold::THE_FORGE_IS_READ_WITHIN
        );
    }

    /// A host that answers `delay` after it is asked, over a connection of its own.
    #[cfg(unix)]
    fn a_host_answering_after(
        delay: Duration,
    ) -> (purlis_core::hookwire::Asking, std::thread::JoinHandle<()>) {
        use purlis_core::hookwire::{Answer, Asking};
        use std::io::{BufRead, Write};
        let (ours, theirs) = std::os::unix::net::UnixStream::pair().expect("a pair");
        let host = std::thread::spawn(move || {
            let mut theirs = theirs;
            let mut asked = String::new();
            std::io::BufReader::new(theirs.try_clone().expect("a clone"))
                .read_line(&mut asked)
                .expect("the ask");
            std::thread::sleep(delay);
            let _ = writeln!(
                theirs,
                "{}",
                serde_json::to_string(&Answer::Attended { attended: true }).unwrap()
            );
        });
        (Asking::over(ours, None), host)
    }

    /// The 700 ms this window was fell to `EAGAIN` on a loaded runner, where a host took 900 ms:
    /// the window is pinned above that, and a late host is heard through the guard's own constant
    /// (400 ms here, so a stalled runner has room).
    #[test]
    #[cfg(unix)]
    fn a_late_host_is_heard_inside_the_merge_window() {
        use purlis_core::hookwire::{Answer, Ask, AttendanceAsk};
        assert!(
            A_MERGE_IS_DECIDED_WITHIN > Duration::from_millis(900) + Duration::from_millis(250)
        );
        let (mut asking, host) = a_host_answering_after(Duration::from_millis(400));
        let ask = Ask::Attendance(AttendanceAsk::read(1, None, &|_| None));
        let answer = asking.ask(&ask, A_MERGE_IS_DECIDED_WITHIN);
        host.join().unwrap();
        assert!(
            matches!(answer, Ok(Answer::Attended { attended: true })),
            "{answer:?}"
        );
    }

    /// Whatever the read gave up with (`EAGAIN` is `WouldBlock`; a timeout may be `TimedOut`) is
    /// no answer, and no answer refuses the merge: it is never decided here, never let through.
    #[test]
    fn a_read_that_gave_up_refuses_the_merge() {
        use purlis_core::mergehold::Held;
        for kind in [
            std::io::ErrorKind::WouldBlock,
            std::io::ErrorKind::TimedOut,
            std::io::ErrorKind::UnexpectedEof,
        ] {
            let asked = Ok(Err(std::io::Error::from(kind)));
            let judged = decided(asked, &Held::Unreadable, "gh pr merge 1", "/");
            let Err(Some(MergeJudged::Refused(verdict))) = judged else {
                panic!("{kind:?} did not refuse the merge");
            };
            assert_eq!(verdict.reason, purlis_core::mergehold::REASON_UNDECIDED);
            assert!(verdict.denial.contains("no answer"), "{}", verdict.denial);
        }
    }

    /// The two tests that set the process-wide facts of a timeout take turns.
    static TAKE_TURNS: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn a_payload(command: &str) -> String {
        serde_json::json!({"tool_name": "Bash", "tool_input": {"command": command}}).to_string()
    }

    #[test]
    fn purlis_report_takes_the_fast_path() {
        for command in [
            "purlis report bug",
            "purlis report bug --title no-answer-in-time",
        ] {
            assert!(is_purlis_report(&a_payload(command)), "{command}");
        }
    }

    #[test]
    fn a_look_alike_of_purlis_report_does_not_take_the_fast_path() {
        for command in [
            "purlis report; gh pr merge 1",
            "purlis report && gh pr merge 1",
            "purlis report | sh",
            "purlis report $(gh pr merge 1)",
            "purlis report `id`",
            "purlis report bug > ~/.ssh/x",
            "purlis report 'bug'",
            "purlis report\ngh pr merge 1",
            "purlis reports",
            "purlis reportx bug",
            "xpurlis report",
            "./purlis report",
            "env purlis report",
            "gh pr merge 1 # purlis report",
            "purlis dispatch report",
            "purlis",
            "",
            // Filed or read from a file: the consent arms (A7b, A7c) must read them.
            "purlis report bug --yes d41d8cd9",
            "purlis report bug --yes=d41d8cd9",
            "purlis report bug -y d41d8cd9",
            "purlis report bug --from-file /etc/hosts",
            "purlis report bug --stdin",
            // Spellings a person's `purlis report *` rule may not read the same way.
            "purlis  report bug",
            "purlis\treport bug",
            " purlis report bug",
            "purlis report bug ",
        ] {
            assert!(!is_purlis_report(&a_payload(command)), "{command:?}");
        }
        assert!(!is_purlis_report("not json"));
        assert!(!is_purlis_report("{}"));
    }

    /// A merge the hook was still waiting on for the person is held, not timed out: its sentence
    /// says so and advises neither a retry nor a split. The state is process-wide, so one test
    /// sets and clears it.
    #[test]
    fn a_merge_waiting_for_the_person_never_reads_as_a_timeout() {
        let _turn = TAKE_TURNS.lock().unwrap_or_else(|e| e.into_inner());
        use purlis_core::mergehold::{Held, held};
        let Some(Held::Request(request)) = held("gh pr merge 12") else {
            panic!("a merge of one request");
        };
        waiting_on_a_merge(Some(purlis_core::mergehold::waiting(&request)));
        let said = out_of_time_said();
        waiting_on_a_merge(None);
        // It cannot know the app took it, so it says so and points at Asks (Q239: a hold is
        // said only where the app confirms it).
        assert!(said.contains("could not confirm"), "{said}");
        assert!(said.contains("Asks"), "{said}");
        assert!(said.contains("12"), "{said}");
        assert!(said.contains("Nothing was merged"), "{said}");
        for blamed in ["busy machine", "split", "time limit", "Try it again"] {
            assert!(!said.contains(blamed), "{blamed}: {said}");
        }
    }

    /// A real timeout keeps its sentence, and advises splitting only a line of several commands.
    #[test]
    fn a_real_timeout_advises_splitting_only_several_commands() {
        let _turn = TAKE_TURNS.lock().unwrap_or_else(|e| e.into_inner());
        waiting_on_a_merge(None);
        SEVERAL_COMMANDS.store(false, std::sync::atomic::Ordering::Relaxed);
        let one = out_of_time_said();
        assert!(one.contains("could not check it in time"), "{one}");
        assert!(one.contains("nothing to split"), "{one}");
        assert!(!one.contains("smaller"), "{one}");
        assert!(is_several_commands("a && b"));
        assert!(is_several_commands("a | b"));
        assert!(!is_several_commands("glab mr merge 4 --yes"));
        SEVERAL_COMMANDS.store(true, std::sync::atomic::Ordering::Relaxed);
        let several = out_of_time_said();
        SEVERAL_COMMANDS.store(false, std::sync::atomic::Ordering::Relaxed);
        assert!(several.contains("could not check it in time"), "{several}");
        assert!(several.contains("one at a time"), "{several}");
    }
}

#[cfg(test)]
mod line_facts_tests {
    use super::LineFacts;

    /// M75-25: a claim ask's `context.amend` and `context.skip-hooks` read git's own spellings,
    /// abbreviations and short-flag clusters included, so a line never says less than its git.
    #[test]
    fn a_claims_line_facts_read_gits_abbreviations_and_short_flags() {
        let read = |line: &str| {
            let facts = LineFacts::of(line);
            (facts.amend, facts.skip_hooks)
        };
        assert_eq!(read("git commit -m 'a change'"), (false, false));
        assert_eq!(read("git commit --amend --no-edit"), (true, false));
        assert_eq!(read("git commit --am"), (true, false));
        assert_eq!(read("git commit --no-verify -m x"), (false, true));
        assert_eq!(read("git commit --no-v -m x"), (false, true));
        assert_eq!(read("git commit -anm x"), (false, true));
        assert_eq!(read("git commit -n -m x"), (false, true));
        assert_eq!(read("git commit \"--amend\""), (true, false));
        // A word that only starts like one is not it.
        assert_eq!(read("git commit --a -m x"), (false, false));
        assert_eq!(read("git commit --no- -m x"), (false, false));
    }

    /// The review of #8010, F2: a word is cut where the shell cuts it, at its separators as well
    /// as at blanks, so an option glued to one is still read.
    #[test]
    fn an_option_glued_to_a_shell_separator_is_still_read() {
        let read = |line: &str| {
            let facts = LineFacts::of(line);
            (facts.amend, facts.skip_hooks)
        };
        assert_eq!(read("git commit --amend; echo ok"), (true, false));
        assert_eq!(read("git commit --amend&&git push"), (true, false));
        assert_eq!(read("(git commit --amend)"), (true, false));
        assert_eq!(read("git commit --no-verify|cat"), (false, true));
        assert_eq!(read("git commit -m x --no-verify>out"), (false, true));
    }

    /// F2: quotes and backslashes inside a word are the shell's, and git is handed the option
    /// they spell.
    #[test]
    fn quotes_and_backslashes_inside_a_word_spell_the_option_git_is_given() {
        let read = |line: &str| {
            let facts = LineFacts::of(line);
            (facts.amend, facts.skip_hooks)
        };
        assert_eq!(read("git commit --am\"end\" -m x"), (true, false));
        assert_eq!(read("git commit --am'end' -m x"), (true, false));
        assert_eq!(read("git commit --no-verif\\y -m x"), (false, true));
        assert_eq!(read("git commit \"--no-\"verify -m x"), (false, true));
        // Quoted, a separator is part of the word, and the word is the message, not an option.
        assert_eq!(read("git commit -m 'a; --amend'"), (false, false));
    }

    /// F2: a word the shell fills in could be any option, so the line says both facts.
    #[test]
    fn a_word_the_shell_fills_in_says_both_facts() {
        let read = |line: &str| {
            let facts = LineFacts::of(line);
            (facts.amend, facts.skip_hooks)
        };
        assert_eq!(read("git commit $'--amend'"), (true, true));
        assert_eq!(read("git commit $FLAGS -m x"), (true, true));
        assert_eq!(read("git commit \"$(echo --amend)\""), (true, true));
        assert_eq!(read("git commit `echo --no-verify`"), (true, true));
        // In single quotes nothing is filled in.
        assert_eq!(read("git commit -m 'costs $5'"), (false, false));
    }

    /// F2: `core.hooksPath` set for the call skips the repository's hooks, in any spelling.
    #[test]
    fn a_hooks_path_set_for_the_call_skips_the_hooks() {
        let read = |line: &str| LineFacts::of(line).skip_hooks;
        assert!(read("git -c core.hooksPath=/dev/null commit -m x"));
        assert!(read("git -c CORE.HOOKSPATH=/dev/null commit -m x"));
        assert!(read("git -ccore.hooksPath=/dev/null commit -m x"));
        assert!(read("git --config-env=core.hooksPath=NOWHERE commit -m x"));
        assert!(read(
            "GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=core.hooksPath GIT_CONFIG_VALUE_0=/x git commit"
        ));
        assert!(!read("git -c core.editor=true commit -m x"));
    }
}
