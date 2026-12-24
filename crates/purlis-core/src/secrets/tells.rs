// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A value a `purlis` command reads from a vault in a chat is told to the app** (#9917), so what
//! the app remembers ([`super::seen`]) holds it as it holds one the app read itself, and masks it
//! wherever it shows that chat's words.
//!
//! **Over the chat's own hook socket and nothing else** ([`crate::hookwire::Ask::VaultValueRead`]):
//! a socket only this user reaches, on a line that carries the chat's token. The value goes and
//! not a digest of it, since what the app remembers is keyed by a key only the app's process
//! holds. It is never spooled, logged or kept: the app makes its own digests of it and lets it go.
//!
//! **It is told before the command has the value**, and the command goes on either way: a chat's
//! work never waits on the app for longer than [`A_VALUE_IS_TOLD_WITHIN`], and nothing is written
//! for later.

use super::Ctx;

/// How long one value waits for the app to take it.
#[cfg(unix)]
const A_VALUE_IS_TOLD_WITHIN: std::time::Duration = std::time::Duration::from_secs(2);

/// **Tells the app that started this chat the value `value`**, read or stored by a `purlis` command
/// that runs in it. Whether the app took it. Nothing is told by the app itself, outside a chat, or
/// of a value [`super::seen`] would not remember.
#[cfg(unix)]
pub(super) fn the_app(ctx: &Ctx, value: &str) -> bool {
    use crate::hookwire::{Answer, Ask, Asking, ChatToken, VaultValueReadAsk};
    if ctx.for_a_chat || super::keyhold::is_the_app() || !may_be_told(value) {
        return false;
    }
    let env = |name: &str| ctx.env.get(name);
    let Some(socket) = env(crate::hookwire::SOCKET_ENV).filter(|socket| !socket.is_empty()) else {
        return false;
    };
    let Some(chat) = super::brokered::chat_number(&env) else {
        return false;
    };
    let Ok(mut asking) = Asking::on(std::path::Path::new(&socket), ChatToken::read(&env)) else {
        return false;
    };
    let told = Ask::VaultValueRead(VaultValueReadAsk {
        chat,
        value: value.to_owned(),
    });
    matches!(
        asking.ask(&told, A_VALUE_IS_TOLD_WITHIN),
        Ok(Answer::Said { .. })
    )
}

/// Where there is no unix socket there is no app to tell.
#[cfg(not(unix))]
pub(super) fn the_app(_ctx: &Ctx, _value: &str) -> bool {
    false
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
