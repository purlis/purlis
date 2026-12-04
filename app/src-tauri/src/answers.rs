// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The sealed answers, for the window** (M75 slice 07a, #7015, part 2; spec §8.10): the state
//! the open project's answers are in, the nevers imported from the old files, and the device id
//! the person confirms. The window draws them; slice 07b refuses on the state.
//!
//! - [`answers_shown`] registers the project at its first open, **imports the person's old
//!   nevers once** (Q320), and reads where the answers stand. It is the window's alone.
//! - [`confirm_device_id`] is **the person's press**: the one place this app makes an
//!   [`answers::Press`]. It names the id the window showed, so an id that changed since is never
//!   confirmed unseen. It is the window's alone, never a link's: a chat's request is not the
//!   person's press.
//! - [`forget_lost_owner_records`] is the person's press of "Forget the lost owner records"
//!   (#7748): the Notice's way out of an owner record that is missing or was changed, and the
//!   window's alone for the same reason.
//! - [`record_root_git`] is the person's press of "Record this repository" (#8761): the Notice's way out
//!   where the project's committed policy reads strict because the `.git` at its folder is not the
//!   one purlis recorded. The window's alone for the same reason. **Refused while a chat of the
//!   project runs without that `.git` held** (#8892, [`crate::chats::Chats::unheld_root_git`]):
//!   the Notice offers Restart chats first, then the press. What the `.git` holds when the person
//!   presses is theirs to vouch for, as in #8761; after it no chat can write it.
//! - [`chats_hold_root_git`] is Publish's wait (#8892): with the `.git` it made standing, empty,
//!   each chat of the project running without it held is restarted at its next pause, and
//!   Publish goes on to `git init` only once every chat holds it.

use purlis_core::secrets::answers::{self, Device, Import, State};

use crate::planes::PlaneId;

/// The device id, as Settings shows it: a display label only, with no rename.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct DeviceShown {
    /// `confirmed`, `unconfirmed` (sealed, waiting for the person) or `unset` (no keyring, a
    /// registry that does not read, or no project opened yet).
    pub state: String,
    /// The id, where one is sealed.
    pub id: Option<String>,
}

/// Where the open project's sealed answers stand.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct AnswersShown {
    /// `fresh`, `holds`, `no-keyring`, `unverifiable` or `deny`.
    pub state: String,
    /// Why the answers are in the deny state, one sentence each; empty otherwise.
    pub deny: Vec<String>,
    /// The nevers imported from the old files, each as `asking -> target`, while those files
    /// are still there to delete.
    pub imported: Vec<String>,
    /// The old files that are safe to delete.
    pub old_files: Vec<String>,
    /// What the import could not do, said for the person; none when it went through or had
    /// nothing to do.
    pub import_failed: Option<String>,
    /// What purlis ignored or cannot do, one sentence each.
    pub notices: Vec<String>,
    /// Whether the store lists an owner record that is missing or fails its seal (Q339.8, #7748):
    /// it reads as no one's, and no new owner record is made while it is listed.
    pub owner_records_lost: bool,
    /// Whether the `.git` at the project's folder is not the one purlis recorded, or none is
    /// recorded (#8761): the project's committed policy reads strict until the person records it.
    pub root_git_unrecorded: bool,
    /// Whether the record of the `.git` at the project's folder was written and purlis has not
    /// yet seen every chat of the project hold it since (#8892): the committed policy reads
    /// strict until it has.
    pub root_git_settling: bool,
    /// **The chats of the project, by number, whose program runs without the `.git` at its
    /// folder held** (#8892): they could still write it, so Record this repository is refused
    /// until each has restarted, and the Notice's Restart chats restarts them.
    pub root_git_unheld: Vec<u32>,
    /// Whether the repository the project's folder is in, above it, is not one purlis recorded,
    /// or a `.git` stands between the folder and it (#8892): the committed policy reads strict,
    /// and recording this project's folder does not change that.
    pub root_git_above: bool,
    /// The device id.
    pub device: DeviceShown,
}

fn state_word(state: &State) -> &'static str {
    match state {
        State::Fresh => "fresh",
        State::Holds => "holds",
        State::NoKeyring => "no-keyring",
        State::Unverifiable => "unverifiable",
        State::Deny(_) => "deny",
    }
}

fn device_shown() -> DeviceShown {
    match answers::device() {
        Device::Confirmed(id) => DeviceShown {
            state: "confirmed".to_owned(),
            id: Some(id),
        },
        Device::Unconfirmed(id) => DeviceShown {
            state: "unconfirmed".to_owned(),
            id: Some(id),
        },
        Device::None => DeviceShown {
            state: "unset".to_owned(),
            id: None,
        },
    }
}

/// Everything [`answers_shown`] reads, for the project at `root`, after registering it and
/// importing its old nevers.
fn read(root: &std::path::Path, chats: &crate::chats::Chats) -> AnswersShown {
    // First open: registered before anything is sealed, so a process inside is never plane-less.
    let _ = answers::register(root);
    let refused = purlis_core::enforcement::root_git_refused(root);
    let import_failed = match answers::import_nevers(root) {
        Ok(Import::Nothing | Import::Already | Import::NotKept | Import::Imported(_)) => None,
        Err(why) => Some(why.to_string()),
    };
    let standing = answers::standing(root);
    let old_files = answers::old_files(root);
    let imported = if old_files.is_empty() || answers::imported_nevers(root) != Some(true) {
        Vec::new()
    } else {
        standing
            .entries
            .iter()
            .filter(|entry| entry.kind == answers::NEVER)
            .map(|entry| entry.text.clone())
            .collect()
    };
    AnswersShown {
        state: state_word(&standing.state).to_owned(),
        deny: standing.causes().iter().map(answers::Deny::said).collect(),
        imported,
        old_files,
        import_failed,
        notices: standing.notices.clone(),
        owner_records_lost: standing.owner_records_lost(),
        root_git_unrecorded: refused
            .is_some_and(|why| why != answers::SETTLING && why != answers::BETWEEN),
        root_git_settling: refused == Some(answers::SETTLING),
        root_git_unheld: chats.unheld_root_git(),
        root_git_above: refused == Some(answers::BETWEEN),
        device: device_shown(),
    }
}

/// **Where the open project's sealed answers stand**, registering it and importing its old
/// nevers on the way (once). The window's alone.
#[tauri::command]
#[specta::specta]
pub(crate) async fn answers_shown(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: PlaneId,
) -> Result<AnswersShown, String> {
    let held = planes.held(&plane)?;
    let root = plane.root().to_path_buf();
    crate::answer("answers_shown", "reading the sealed answers", move || {
        // A record left settling (an earlier run of the app quit before it looked again) settles
        // where every chat running now holds the `.git` (#8892).
        held.chats().settle_root_git();
        Ok(read(&root, held.chats()))
    })
    .await
}

/// **The person confirms the device id the window showed.** Made here and nowhere else: the
/// press is the person's in their window, never a chat's, so this command is the window's alone
/// (`session_protocol::ui::WINDOW_ONLY`). Refused where the id is not the one shown.
#[tauri::command]
#[specta::specta]
#[allow(
    clippy::disallowed_methods,
    reason = "the window's command layer is the one place that makes the person's press"
)]
pub(crate) async fn confirm_device_id(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: PlaneId,
    id: String,
) -> Result<DeviceShown, String> {
    planes.held(&plane)?;
    crate::answer("confirm_device_id", "confirming the device id", move || {
        answers::confirm_device(&answers::Press::of_the_persons_press(), &id)?;
        Ok(device_shown())
    })
    .await
}

/// **The person forgets the lost owner records** of the open project (#7748): what they named is
/// no chat's from now on, and the next chat to claim it owns it. The Notice's way out of a record
/// that is missing or was changed, which otherwise keeps purlis from recording any new owner. The
/// press is the person's in their window, so this command is the window's alone
/// (`session_protocol::ui::WINDOW_ONLY`). Answers where the sealed answers stand now.
#[tauri::command]
#[specta::specta]
#[allow(
    clippy::disallowed_methods,
    reason = "the window's command layer is the one place that makes the person's press"
)]
pub(crate) async fn forget_lost_owner_records(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: PlaneId,
) -> Result<AnswersShown, String> {
    let held = planes.held(&plane)?;
    let root = plane.root().to_path_buf();
    let press = answers::Press::of_the_persons_press();
    crate::answer(
        "forget_lost_owner_records",
        "forgetting the lost owner records",
        move || {
            purlis_core::policy::owner::forget_lost_records(&press, &root).map_err(|why| {
                format!("purlis could not forget the lost owner records, so nothing changed: {why}")
            })?;
            Ok(read(&root, held.chats()))
        },
    )
    .await
}

/// **The person records the `.git` standing at the open project's folder** (#8761): the Notice's
/// way out where the project's committed policy reads strict because that `.git` is not the one
/// purlis recorded (their own `git init` after the project was registered, say). The press is the
/// person's in their window, so this command is the window's alone
/// (`session_protocol::ui::WINDOW_ONLY`). Answers where the sealed answers stand now.
///
/// **Refused while a chat of the project could still write that `.git`** (#8892,
/// [`refused_while_unheld`]): what the person vouches for is what the `.git` holds as they press,
/// and nothing may change it after.
#[tauri::command]
#[specta::specta]
#[allow(
    clippy::disallowed_methods,
    reason = "the window's command layer is the one place that makes the person's press"
)]
pub(crate) async fn record_root_git(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: PlaneId,
) -> Result<AnswersShown, String> {
    let held = planes.held(&plane)?;
    let root = plane.root().to_path_buf();
    let press = answers::Press::of_the_persons_press();
    crate::answer(
        "record_root_git",
        "recording the project's .git",
        move || {
            refused_while_unheld(held.chats())?;
            answers::record_root_git(&press, &root).map_err(|why| {
                format!("purlis could not record the project's .git, so nothing changed: {why}")
            })?;
            // Every chat holds it: the mark goes at once.
            held.chats().settle_root_git();
            Ok(read(&root, held.chats()))
        },
    )
    .await
}

/// **Why the person's press of Record this repository is refused now, if it is** (#8892): a chat
/// of the project runs without the `.git` at its folder held, or one is starting. Nothing is
/// recorded then.
pub(crate) fn refused_while_unheld(chats: &crate::chats::Chats) -> Result<(), String> {
    let unheld = chats.unheld_root_git();
    if !unheld.is_empty() {
        return Err(format!(
            "purlis did not record the repository: {} started before it and can still write \
             to it. Press Restart chats, and record it once they have started again.",
            chats_named(&unheld)
        ));
    }
    if chats.starts_under_way() {
        return Err(
            "purlis did not record the repository: a chat of this project is starting. Try \
             again once it has started."
                .to_owned(),
        );
    }
    Ok(())
}

/// The chats numbered `sessions`, as a sentence names them: "chat 3", "chats 3 and 5",
/// "chats 3, 5 and 8".
fn chats_named(sessions: &[u32]) -> String {
    let numbers: Vec<String> = sessions.iter().map(u32::to_string).collect();
    match numbers.as_slice() {
        [] => "no chat".to_owned(),
        [one] => format!("chat {one}"),
        [first @ .., last] => format!("chats {} and {last}", first.join(", ")),
    }
}

/// **How long Publish waits for the project's chats to hold the `.git` it made** (#8892): a chat
/// restarts at its next pause, so one in a long turn may not come back in it, and Publish then
/// stops and takes the `.git` back rather than fill one a chat can still write.
pub(crate) const HOLD_WAIT: std::time::Duration = std::time::Duration::from_secs(120);

/// How long a restart's old run may still have programs left once its close returned: its
/// process group is hung up at the close and killed half a second later (`purlis_terminal`'s
/// `HANGUP_GRACE`), on a thread of its own. Waited out once after any restart, before Publish
/// goes on.
const OLD_RUNS_GONE: std::time::Duration = std::time::Duration::from_secs(1);

/// How often Publish looks again while it waits.
const LOOK_AGAIN: std::time::Duration = std::time::Duration::from_millis(250);

/// What Publish's wait ([`chats_hold_root_git`]) does with the project's chats: the window's own
/// acts, a test's stand-ins.
pub(crate) struct Restarts<'a> {
    /// Whether chat `session` is at a pause between turns, where a restart cuts nothing off.
    pub(crate) at_a_pause: &'a dyn Fn(u32) -> bool,
    /// Restarts chat `session` on its conversation: the new run's number, or none where it is
    /// not restarted yet and still owed it.
    pub(crate) restart: &'a dyn Fn(u32) -> Result<Option<u32>, String>,
    /// Whether the person called Publish off.
    pub(crate) called_off: &'a dyn Fn() -> bool,
}

/// **Every chat of the project holds its root `.git`, or Publish stops** (#8892): each chat that
/// runs without it held ([`crate::chats::Chats::unheld_root_git`]) is owed a restart and
/// restarted at its next pause, and this waits, at most `wait`, until none runs without it and no
/// start is under way, then the old runs' process groups' grace. The error, the sentence
/// Publish says, names the chats that did not come back holding it.
pub(crate) fn chats_hold_root_git(
    chats: &crate::chats::Chats,
    how: &Restarts<'_>,
    wait: std::time::Duration,
) -> Result<(), String> {
    let deadline = std::time::Instant::now() + wait;
    let mut old_runs_gone_at: Option<std::time::Instant> = None;
    let mut trouble: std::collections::BTreeMap<u32, String> = std::collections::BTreeMap::new();
    loop {
        if (how.called_off)() {
            return Err("you cancelled it".to_owned());
        }
        let unheld = chats.owe_restart_for_root_git();
        if unheld.is_empty() && !chats.starts_under_way() {
            match old_runs_gone_at {
                Some(at) if std::time::Instant::now() < at => {}
                _ => return Ok(()),
            }
        }
        for session in &unheld {
            if !(how.at_a_pause)(*session) {
                continue;
            }
            match (how.restart)(*session) {
                Ok(Some(_)) => {
                    trouble.remove(session);
                    old_runs_gone_at = Some(std::time::Instant::now() + OLD_RUNS_GONE);
                }
                Ok(None) => {}
                Err(why) => {
                    trouble.insert(*session, why);
                }
            }
        }
        if std::time::Instant::now() >= deadline {
            let mut said = if unheld.is_empty() {
                "a chat of this project was still starting".to_owned()
            } else {
                format!(
                    "{} did not start again with the project's .git held within {} seconds, so \
                     it could still write it",
                    chats_named(&unheld),
                    wait.as_secs()
                )
            };
            for (session, why) in trouble.iter().filter(|(one, _)| unheld.contains(one)) {
                said.push_str(&format!(" (chat {session}: {why})"));
            }
            said.push_str(". Let each chat finish its turn, or end it, then Retry");
            return Err(said);
        }
        std::thread::sleep(LOOK_AGAIN);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chats_are_named_as_a_sentence_names_them() {
        assert_eq!(chats_named(&[3]), "chat 3");
        assert_eq!(chats_named(&[3, 5]), "chats 3 and 5");
        assert_eq!(chats_named(&[3, 5, 8]), "chats 3, 5 and 8");
    }

    #[test]
    fn the_device_is_said_in_one_of_three_words() {
        // Outside the app there is no registry to read: unset, never a guess.
        let shown = device_shown();
        assert!(["confirmed", "unconfirmed", "unset"].contains(&shown.state.as_str()));
        assert_eq!(shown.id.is_some(), shown.state != "unset");
    }

    #[test]
    fn the_presses_on_the_sealed_answers_are_the_windows_alone() {
        // Each is the person's press in their window: a link or a chat that reached one would
        // confirm a device id or free a lost owner's branch for a first claim unseen.
        for command in [
            "confirm_device_id",
            "forget_lost_owner_records",
            "record_root_git",
        ] {
            assert!(
                purlis_session_protocol::ui::WINDOW_ONLY.contains(&command),
                "{command}"
            );
        }
    }

    #[test]
    fn every_state_has_its_own_word() {
        let words = [
            state_word(&State::Fresh),
            state_word(&State::Holds),
            state_word(&State::NoKeyring),
            state_word(&State::Unverifiable),
            state_word(&State::Deny(Vec::new())),
        ];
        let mut unique = words.to_vec();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), words.len());
    }
}
