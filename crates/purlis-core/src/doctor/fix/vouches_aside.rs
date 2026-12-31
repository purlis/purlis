// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`set-vouches-aside`** (#10504): this machine's record of vouches, moved aside when it can't
//! be read ([`requestvouch::set_aside`]), so that chats can vouch again.
//!
//! Refused from inside a chat: the record can hold a *not ready*, which holds a merge, so
//! dropping it is the person's act. That refusal reads the environment, which a chat could
//! change; what holds a sandboxed chat is the floor, which denies it the folder.

use super::Fixed;
use crate::doctor::short_path;
use crate::forge::requestvouch;

/// How the person sets the record aside.
pub(crate) const HOW: &str = "run `purlis doctor --fix set-vouches-aside` in a terminal, or \
                              press Fix in the app's Doctor";

/// Applies the fix to this machine's record, where it has one.
pub(super) fn apply() -> Fixed {
    let in_a_chat = [
        crate::hookwire::CHAT_ENV,
        crate::active::SESSION_ID_ENV,
        crate::hookwire::SANDBOXED_ENV,
    ]
    .into_iter()
    .any(|name| crate::envvar::var(name).is_some_and(|value| !value.is_empty()));
    if in_a_chat {
        return Fixed::Refused(format!(
            "only the person can set the record of vouches aside, so it is not done from inside \
             a chat; nothing was moved. The person can {HOW}."
        ));
    }
    let Some(config_root) = crate::machine::config_root_if_there() else {
        return nothing_to_do();
    };
    match requestvouch::set_aside(&config_root) {
        Ok(Some(aside)) => Fixed::Ran {
            said: vec![format!(
                "✓ set the record of vouches aside: it is `{}` now. Merges that need a vouch are \
                 refused until a chat vouches again.",
                short_path(&aside)
            )],
            complete: true,
        },
        Ok(None) => nothing_to_do(),
        Err(why) => Fixed::Refused(format!(
            "`{}` could not be set aside: {why}; nothing was moved",
            short_path(&requestvouch::file_in(&config_root))
        )),
    }
}

fn nothing_to_do() -> Fixed {
    Fixed::Ran {
        said: vec!["✓ no record of vouches here fails to read — nothing to do.".to_owned()],
        complete: true,
    }
}
