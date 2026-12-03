// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`purlis inbox`: what is waiting for the person in needs-you** (M75 slice 19, #7028; spec
//! §8.5, Q314.5).
//!
//! An ask that reached nobody (the chat is unattended, or no window can be reached) was refused
//! and raised as one needs-you item ([`purlis_core::policy::needsyou`]). This command lists them
//! and **denies or dismisses** one, from a machine with no window too.
//!
//! **There is no allow verb, and there cannot be one here.** An allow loosens what a chat may do,
//! so it takes the person's press ([`purlis_core::secrets::answers::Press`]), which only the
//! window makes: this command has none to pass. A headless machine loosens only through the
//! Organisation (spec §8.5).
//!
//! **What it lists is held to the caps in force** in the project it runs in (`asks.needs-you-*`,
//! read through the policy's limits); outside any project it holds none. **A deny or a dismiss
//! holds no cap and writes only the item it answers**: needs-you is the machine's, so one
//! project's caps never evict another project's item (review of #7471, round 2).
//!
//! **A chat cannot read it**: its sandbox is denied the needs-you folder, and it is told that
//! needs-you is the person's to read.

use std::process::ExitCode;

use purlis_core::policy::needsyou::{Caps, Item, Store, Why};
use purlis_core::shown;

/// `purlis inbox`: the asks refused because nobody could be asked.
#[derive(clap::Subcommand, Debug)]
pub enum InboxCommand {
    /// List what is waiting: one line per rule, resource, workspace and request, with how many
    /// chats asked and when last.
    List {
        /// Print the items as JSON, one array.
        #[arg(long)]
        json: bool,
    },
    /// Deny an item: the chats that asked are told at their next call, and it is not asked again
    /// until the chat asks anew. Allowing is the window's alone.
    Deny {
        /// The item's id, or the start of it, as `list` prints it.
        id: String,
    },
    /// Dismiss an item: it leaves the list and nobody is told.
    Dismiss {
        /// The item's id, or the start of it, as `list` prints it.
        id: String,
    },
}

/// Runs `purlis inbox …`.
pub fn run(command: &InboxCommand) -> ExitCode {
    let Some(store) = Store::here() else {
        eprintln!(
            "purlis: there is no data folder here that purlis may write in, so there is nothing \
             in needs-you. Set $PURLIS_DATA_HOME to one."
        );
        return ExitCode::FAILURE;
    };
    match command {
        InboxCommand::List { json } => list(&store, *json, caps_here()),
        // An answer holds no cap: the store is the machine's, and this project's caps must never
        // evict another project's item (review of #7471, round 2).
        InboxCommand::Deny { id } => {
            answer(&store, id, "Denied", |store, id| store.deny(id, now()))
        }
        InboxCommand::Dismiss { id } => {
            answer(&store, id, "Dismissed", |store, id| store.dismiss(id))
        }
    }
}

/// **The needs-you caps in force where this runs**: the project's, where it runs in one, and
/// none outside any (review of #7472).
fn caps_here() -> Caps {
    std::env::current_dir()
        .ok()
        .and_then(|cwd| purlis_core::plane::find_root(&cwd).ok())
        .map_or_else(Caps::none, |root| {
            Caps::from_limits(&|key| purlis_core::policy::decide::limit_in_plane(&root, key))
        })
}

/// **What a failure to read or change needs-you is said as**: a chat's sandbox is denied its
/// folder, so there it is the person's to read, from their own terminal (review of #7472).
fn failed(doing: &str, why: &std::io::Error) -> String {
    if why.kind() == std::io::ErrorKind::PermissionDenied && crate::brokered::in_a_chat() {
        "purlis: needs-you is the person's to read and answer, and a chat may not open it. Ask \
         the person to run `purlis inbox` in their own terminal, or to answer it in the window."
            .to_owned()
    } else {
        format!("purlis: could not {doing} needs-you ({why})")
    }
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

fn list(store: &Store, json: bool, caps: Caps) -> ExitCode {
    let record = match store.read(now(), caps) {
        Ok(record) => record,
        Err(why) => {
            eprintln!("{}", failed("read", &why));
            return ExitCode::FAILURE;
        }
    };
    if json {
        match serde_json::to_string(record.items()) {
            Ok(text) => println!("{text}"),
            Err(why) => {
                eprintln!("purlis: could not write the items as JSON ({why})");
                return ExitCode::FAILURE;
            }
        }
        return ExitCode::SUCCESS;
    }
    if record.items().is_empty() {
        println!("Nothing is waiting in needs-you.");
        return ExitCode::SUCCESS;
    }
    for item in record.items().iter().rev() {
        println!("{}", line(item, now()));
    }
    ExitCode::SUCCESS
}

/// How much of an item's action, resource and request `list` prints.
const SHOWN_ACTION: usize = 64;
const SHOWN_RESOURCE: usize = 160;
const SHOWN_REQUEST: usize = 160;
const SHOWN_NARROWING: usize = 160;

/// **What an Allow would also cover**: the resource's kind and the narrowing the request carried
/// (`force=true`, `port=8080`), which a grant is matched on, so the person sees them before they
/// allow (review round 3, N2).
fn narrowing_said(item: &Item) -> String {
    let kind = if item.resource_kind.is_empty() {
        "unknown"
    } else {
        &item.resource_kind
    };
    let narrowing = if item.narrowing.is_empty() {
        "none".to_owned()
    } else {
        item.narrowing
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    format!(
        "kind {}; narrowing {}",
        shown::one_line(kind, SHOWN_ACTION),
        shown::one_line(&narrowing, SHOWN_NARROWING)
    )
}

/// **One item as `list` prints it**: its id, what it asks, where, who and when.
fn line(item: &Item, now: u64) -> String {
    let chats = if item.chat_count() == 1 {
        "1 chat".to_owned()
    } else {
        format!("{} chats", item.chat_count())
    };
    // What an Allow would cover is the action, the resource and the request, each marked and on
    // one line; `said` is only what the chat's host called it.
    format!(
        "{}  {}  [{} in {}; rule {}]  {chats}, last {} ago ({})\n    resource: {}\n    covers: {}\n    request: {}",
        item.key.id(),
        item.said,
        shown::one_line(&item.action, SHOWN_ACTION),
        item.key.workspace,
        item.key.rule,
        ago(now.saturating_sub(item.last)),
        because(item.why),
        shown::one_line(&item.key.resource, SHOWN_RESOURCE),
        narrowing_said(item),
        shown::one_line(&item.request, SHOWN_REQUEST),
    )
}

fn because(why: Why) -> &'static str {
    match why {
        Why::Unattended => "nobody at the chat",
        Why::NoWindow => "no window reachable",
        Why::NoAnswer => "not answered in time",
    }
}

fn ago(seconds: u64) -> String {
    match seconds {
        0..=59 => format!("{seconds} s"),
        60..=3599 => format!("{} min", seconds / 60),
        3600..=86_399 => format!("{} h", seconds / 3600),
        _ => format!("{} d", seconds / 86_400),
    }
}

fn answer(
    store: &Store,
    id: &str,
    did: &str,
    act: impl FnOnce(&Store, &str) -> std::io::Result<Option<Item>>,
) -> ExitCode {
    match act(store, id) {
        Ok(Some(item)) => {
            println!("{did}: {}", item.said);
            ExitCode::SUCCESS
        }
        Ok(None) => {
            eprintln!(
                "purlis: no one item in needs-you has an id starting {id:?}. `purlis inbox list` \
                 prints the ids."
            );
            ExitCode::FAILURE
        }
        Err(why) => {
            eprintln!("{}", failed("change", &why));
            ExitCode::FAILURE
        }
    }
}
