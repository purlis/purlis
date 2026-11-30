// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Where a chat's start has got to** (#7865 part 2): the step of the step contract under way for
//! the Start this window began last, which Start chat says in plain words while it waits, with
//! the seconds since Start was pressed. Read from what the steps keep in memory while each runs
//! (`steps::under_way`); a step a runner makes on its own machine is not among them.

/// **The step under way for the chat starting now**, by its name in the step contract
/// (`runner_start`), or none: no Start runs, or none of its steps has begun.
#[tauri::command]
#[specta::specta]
pub fn start_chat_step() -> Option<String> {
    purlis_session_protocol::steps::under_way().map(str::to_owned)
}
