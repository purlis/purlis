// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`purlis phone`** (#9758, ADR 0136 §8): the phones paired with this machine, and taking one
//! out, from the person's own terminal. It asks the session host, as `terminal`: the host holds
//! the records and ends a removed phone's links. It reads no file of its own.
//!
//! **Nothing here runs in a chat.** It is refused before a host is looked for, as a courtesy; the
//! host refuses a chat every scope (ADR 0068 §5).

use clap::Subcommand;
use purlis_session_protocol::phones::PairedPhone;

use crate::voice;

/// What a command in a chat is told.
const IN_A_CHAT: &str = "this runs in your own terminal, not in a chat: a chat may neither see \
     nor remove your phones. Open a terminal and run the same command there";

/// What a terminal is told with no session host to ask.
#[cfg(unix)]
const NO_HOST: &str = "no purlis session host is running, and it keeps your phones. Open purlis, \
     then run this again";

#[derive(Subcommand)]
pub enum PhoneCommand {
    /// List the phones paired with this computer: each one's name, its id, and when it was last
    /// connected.
    List,
    /// Remove a paired phone. Its connection ends at once, and it has to be paired again to come
    /// back.
    Remove {
        /// The phone's id or its name, as `purlis phone list` shows them.
        phone: String,
    },
}

pub fn run(command: &PhoneCommand) -> std::process::ExitCode {
    match ran(&purlis_core::envvar::var, command) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(why) => {
            voice::err(why);
            std::process::ExitCode::FAILURE
        }
    }
}

/// [`run`], with the environment read through `env`.
fn ran(env: &dyn Fn(&str) -> Option<String>, command: &PhoneCommand) -> Result<(), String> {
    if crate::gradelink::in_a_chat(env) {
        return Err(IN_A_CHAT.to_owned());
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|why| format!("the session host could not be asked ({why})"))?;
    runtime.block_on(asking(command))
}

#[cfg(not(unix))]
async fn asking(_command: &PhoneCommand) -> Result<(), String> {
    Err("phones are paired with a computer on macOS or Linux only".to_owned())
}

#[cfg(unix)]
async fn asking(command: &PhoneCommand) -> Result<(), String> {
    use crate::gradelink::NotLinked;
    use purlis_session_protocol::session::{CallError, Client, UNKNOWN_COMMAND};
    let link = crate::gradelink::linked_as_terminal()
        .await
        .map_err(|not| match not {
            NotLinked::NoHost => NO_HOST.to_owned(),
            NotLinked::Refused(why) => format!("the session host refused this terminal ({why})"),
        })?;
    let (client, _views, _events) = Client::new(link);
    let refused = |why: CallError| match why.refusal() {
        Some(refusal) if refusal.code == UNKNOWN_COMMAND => {
            "the running purlis is older than this command and pairs no phone: update it".to_owned()
        }
        Some(refusal) => refusal.why.clone(),
        None => format!("the session host did not answer ({why})"),
    };
    let phones = client.phones().await.map_err(refused)?.phones;
    match command {
        PhoneCommand::List => {
            if phones.is_empty() {
                voice::info("No phone is paired with this computer.");
            }
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |since| since.as_secs());
            for phone in &phones {
                println!("{}", line(phone, now));
            }
        }
        PhoneCommand::Remove { phone } => {
            let found = named(&phones, phone)?;
            client.remove_phone(&found.device).await.map_err(refused)?;
            voice::ok(format!(
                "Removed {}. It has to be paired again to come back.",
                plain(&found.name)
            ));
        }
    }
    Ok(())
}

/// `name` with nothing in it a terminal would act on.
#[cfg_attr(not(any(unix, test)), expect(dead_code, reason = "no host runs here"))]
fn plain(name: &str) -> String {
    name.chars().filter(|one| !one.is_control()).collect()
}

/// One phone as `list` prints it: its name, its id and when it was last connected.
#[cfg_attr(not(any(unix, test)), expect(dead_code, reason = "no host runs here"))]
fn line(phone: &PairedPhone, now: u64) -> String {
    let seen = match phone.last_seen {
        _ if phone.linked => "connected now".to_owned(),
        Some(at) => format!(
            "last connected {}",
            purlis_core::cistate::ago(now.saturating_sub(at))
        ),
        None => "never connected".to_owned(),
    };
    format!("{}  {}  {seen}", plain(&phone.name), phone.device)
}

/// The phone `said` names: by its id, or by its name where one phone alone has it.
#[cfg_attr(not(any(unix, test)), expect(dead_code, reason = "no host runs here"))]
fn named<'a>(phones: &'a [PairedPhone], said: &str) -> Result<&'a PairedPhone, String> {
    if let Some(found) = phones.iter().find(|phone| phone.device == said) {
        return Ok(found);
    }
    let mut called = phones.iter().filter(|phone| phone.name == said);
    match (called.next(), called.next()) {
        (Some(found), None) => Ok(found),
        (Some(_), Some(_)) => Err(format!(
            "more than one phone is named {}, so none was removed: give the id `purlis phone \
             list` shows",
            plain(said)
        )),
        (None, _) => Err(format!(
            "no paired phone is {}, so none was removed. `purlis phone list` shows them",
            plain(said)
        )),
    }
}

#[cfg(test)]
mod tests;
