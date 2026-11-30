// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Where a chat's start has got to** (#7865 part 2): the step of the step contract under way for
//! the Start the window named as the person pressed Start (`Boxes::start`), which Start chat says
//! in plain words while it waits, with the seconds since Start was pressed. Keyed by that Start,
//! so another start's step is never said of this one. Read from what the steps keep in memory
//! while each runs (`steps::under_way_for`); a step a runner makes on its own machine is not
//! among them.

/// **The step under way for the Start `start`**, by its name in the step contract
/// (`runner_start`), or none: it has not begun one, has ended, or `start` names no Start.
#[tauri::command]
#[specta::specta]
pub fn start_chat_step(start: String) -> Option<String> {
    let start = purlis_session_protocol::steps::StartId::parse(&start)?;
    purlis_session_protocol::steps::under_way_for(&start).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use purlis_session_protocol::steps::{self, Name, StartId};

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
        assert_eq!(theirs_said.as_deref(), Some("runner_start"));
        assert_eq!(no_id, None);
    }
}
