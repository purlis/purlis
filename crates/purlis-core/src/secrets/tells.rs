// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A value a `purlis` command reads from a vault in a chat is told to the app** (#9917), which
//! masks it in what a phone is shown of a chat ([`super::seen::Teller`]).
//!
//! **Over the chat's own hook socket and nothing else** ([`crate::hookwire::Ask::VaultValueRead`]):
//! a socket only this user reaches, on a line that carries the chat's token. The value goes and
//! not a digest of it, since what the app remembers is keyed by a key only the app's process
//! holds. It is never spooled, logged or kept: the app makes its own digests of it and lets it go.
//!
//! **Told as it is read, and printed only once it was taken** ([`before_it_is_printed`]): `purlis
//! secret get --reveal` in a chat says why where the app did not take the value. A command
//! that hands a value on without printing it goes on either way, and never waits for longer than
//! [`A_VALUE_IS_TOLD_WITHIN`].

use super::Ctx;
use super::VaultError;

/// How long one value waits for the app to take it.
#[cfg(unix)]
const A_VALUE_IS_TOLD_WITHIN: std::time::Duration = std::time::Duration::from_secs(2);

/// What became of a value there was to tell.
#[derive(Debug, PartialEq, Eq)]
#[cfg_attr(
    not(unix),
    allow(dead_code, reason = "with no unix socket there is no app to tell")
)]
pub(super) enum Told {
    /// The app took it.
    Taken,
    /// There is no app to tell: this is the app, or no chat, or it is nothing
    /// [`super::seen`] would keep.
    NotToTell,
    /// The app did not take it, for this reason.
    Not(String),
}

/// **Tells the app that started this chat the value `value`**, read or stored by a `purlis` command
/// that runs in it.
#[cfg(unix)]
pub(super) fn the_app(ctx: &Ctx, value: &str) -> Told {
    use crate::hookwire::{Answer, Ask, Asking, ChatToken, VaultValueReadAsk};
    if ctx.for_a_chat
        || super::keyhold::is_the_app()
        || !super::cmd::in_a_chat(ctx)
        || value.trim().len() < super::seen::SHORTEST
    {
        return Told::NotToTell;
    }
    let too_long = !may_be_told(value);
    let env = |name: &str| ctx.env.get(name);
    let reached = env(crate::hookwire::SOCKET_ENV)
        .filter(|socket| !socket.is_empty())
        .zip(super::brokered::chat_number(&env));
    let Some((socket, chat)) = reached else {
        return Told::Not("this chat does not say how to reach the window".to_owned());
    };
    let told = Ask::VaultValueRead(VaultValueReadAsk {
        chat,
        // One too long is never told: an empty one says that there was one.
        value: if too_long {
            String::new()
        } else {
            value.to_owned()
        },
        kept_at_home: false,
    });
    let answer = Asking::on(std::path::Path::new(&socket), ChatToken::read(&env))
        .and_then(|mut asking| asking.ask(&told, A_VALUE_IS_TOLD_WITHIN));
    match answer {
        _ if too_long => Told::Not("it is too long to be masked".to_owned()),
        Ok(Answer::Said { .. }) => Told::Taken,
        Ok(Answer::No { why }) => Told::Not(why),
        Ok(_) => Told::Not("the window gave another answer, so try again in a moment".to_owned()),
        Err(_) => {
            Told::Not("the window did not answer in time, so try again in a moment".to_owned())
        }
    }
}

/// Where there is no unix socket there is no app to tell.
#[cfg(not(unix))]
pub(super) fn the_app(_ctx: &Ctx, _value: &str) -> Told {
    Told::NotToTell
}

/// **Tells the app `value` before it is printed in a chat**, or says why it is not to be: the app
/// did not take it, so it could not mask it where a phone reads that chat.
pub(super) fn before_it_is_printed(ctx: &Ctx, value: &str) -> Result<(), VaultError> {
    match the_app(ctx, value) {
        Told::Taken | Told::NotToTell => Ok(()),
        Told::Not(why) => Err(VaultError::new(format!(
            "The value is not printed, since purlis's window could not take it to mask it in this \
             chat: {why}. You can also hand it to a command with `purlis secret exec`."
        ))),
    }
}

/// **Whether `value` may be told, and taken**: long enough to be remembered
/// ([`super::seen::SHORTEST`]), more than blanks, and no longer than
/// [`crate::hookwire::A_VALUE_TOLD_IS_AT_MOST`].
pub fn may_be_told(value: &str) -> bool {
    value.trim().len() >= super::seen::SHORTEST
        && value.len() <= crate::hookwire::A_VALUE_TOLD_IS_AT_MOST
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_too_short_too_long_or_blank_is_not_told() {
        let most = crate::hookwire::A_VALUE_TOLD_IS_AT_MOST;
        for (value, may) in [
            (String::new(), false),
            ("q7z".to_owned(), false),
            (" q7z \n".to_owned(), false),
            (" ".repeat(40), false),
            ("q7z9".to_owned(), true),
            ("x".repeat(most), true),
            ("x".repeat(most + 1), false),
        ] {
            assert_eq!(may_be_told(&value), may, "{} bytes", value.len());
        }
    }
}
