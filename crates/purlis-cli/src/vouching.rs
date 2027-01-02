// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The `vouch` tool's half in the chat** (#10645): it hands what the chat says of a request's
//! head to the app that started the chat, over the chat's own hook socket, and says what the app
//! answered. The app alone judges and records it. No `purlis` command does this.

use std::time::Duration;

use purlis_core::forge::requestvouch::posting::COMMENT_WITHIN;
use purlis_core::hookwire::{Answer, Ask, NOTHING_ANSWERS};
use purlis_core::repocmd::Say;

/// How long the app may take: it asks the forge twice, each for at most 10 seconds, may wait 5 for
/// its record, and then posts the comment.
const RECORDED_WITHIN: Duration = Duration::from_secs(40).saturating_add(COMMENT_WITHIN);

/// The app's answer to a vouch with these arguments.
pub fn vouch(args: &serde_json::Map<String, serde_json::Value>) -> Result<String, String> {
    // Read before the app is asked, and for this chat once its number is known.
    let asked = purlis_core::chattools::vouch_args(args, 0)?;
    let answer = crate::brokered::asked(
        |chat| Ask::Vouch(Box::new(purlis_core::hookwire::VouchAsk { chat, ..asked })),
        RECORDED_WITHIN,
    );
    match answer {
        Ok(Ok(Answer::Said { lines, .. })) => Ok(text_of(&lines)),
        Ok(Ok(Answer::No { why })) if why != NOTHING_ANSWERS => Err(why),
        Ok(Ok(_)) => Err(
            "Nothing was recorded: the app that started this chat doesn't answer a vouch. The \
             person can update purlis."
                .to_owned(),
        ),
        Ok(Err(why)) if !crate::brokered::not_taken(&why) => Err(
            "The app didn't answer in time, so purlis can't say whether it was recorded. Vouch \
             again: the last one counts."
                .to_owned(),
        ),
        Ok(Err(_)) | Err(_) => Err(
            "Nothing was recorded: only the app that started this chat records a vouch, and none \
             answered. A chat started from purlis's window can vouch."
                .to_owned(),
        ),
    }
}

/// What the app said, as text.
pub(crate) fn text_of(lines: &[Say]) -> String {
    let text = lines.iter().map(|line| match line {
        Say::Info(t) | Say::Done(t) | Say::Warn(t) | Say::Fail(t) | Say::Plain(t) => t.to_string(),
        Say::Out(t) => t.clone(),
    });
    text.collect::<Vec<_>>().join("\n")
}
