// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The one link a phone is paired over** (#9760, ADR 0136 §4), from its completed handshake:
//! the phone introduces itself, its number is typed on this computer, and it hears that it is
//! paired. Nothing else is served on it.

use purlis_client_protocol::pairing::{BringsKey, HomeSays, Introduction, name_kept};
use purlis_client_protocol::signed::{self, PhoneKey};
use purlis_session_protocol::hostlink::LinkRefused;
use purlis_session_protocol::hostlink::phone::{self as link, Handshaken};
use purlis_session_protocol::phones::PairingEnded;
use tokio::io::{AsyncRead, AsyncWrite};

use super::{Heard, Introduced, Spent};
use crate::Hosting;
use crate::asks::answers::hex;
use crate::phones::route::Route;
use crate::phones::{Gave, HeldKey, PhoneRecord, from_hex};

/// The longest version of the app a phone gives.
const MOST_APP_CHARS: usize = 64;

const NOT_UNDERSTOOD: &str = "This computer's purlis does not understand this phone's";
const NOT_THE_PHONE_IT_WAS: &str =
    "This phone did not prove that it is the one it was. Forget the pairing on it, then pair again";
const NOT_ITS_KEYS: &str = "This phone did not prove the keys it brought";
/// An app from before approval keys names no kind of key: no new pairing is made with an old one.
const NAMES_NO_KIND: &str = "Update purlis on this phone, then pair again";
const PAIRED_ALREADY: &str = "This phone is paired with this computer already";
const ANOTHERS_KEY: &str = "This phone's key is in use already";

/// **Pairs the phone at the other end of `link`**, whose handshake spent the live code, or tells
/// it why it is not paired.
pub(crate) async fn serve<S>(
    hosting: &Hosting,
    route: &Route,
    mut link: Handshaken<S>,
    mut spent: Spent,
) where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let pairing = route.pairing();
    // A phone that goes away, or a listener that closes, ends its pairing and no later one.
    let _ends = EndsWithIt {
        hosting,
        route,
        number: spent.number,
    };
    hosting.phones_changed();
    let introduced =
        tokio::time::timeout_at(spent.until, introduction(hosting, route, &mut link)).await;
    let phone = match introduced {
        Ok(Ok(Ok(phone))) => phone,
        Ok(Ok(Err(why))) => {
            pairing.left(spent.number, PairingEnded::Refused);
            let _ = said(&mut link, &HomeSays::NotPaired { why: why.into() }).await;
            return;
        }
        Ok(Err(_)) => return,
        Err(_) => {
            // Looked at, so it ends as one that ran out.
            let _ = pairing.now();
            return;
        }
    };
    let number = link::number(link.hash());
    if !pairing.introduced(spent.number, phone, number) {
        // Cancelled meanwhile: its phone hears why, below.
    } else if said(&mut link, &HomeSays::Waiting {}).await.is_err() {
        return;
    }
    hosting.phones_changed();
    loop {
        let heard = spent.heard.borrow_and_update().clone();
        match heard {
            Heard::Nothing => {}
            Heard::Paired(device) => {
                let (service, host) = route.names();
                let paired = HomeSays::Paired {
                    device,
                    service,
                    host,
                };
                let _ = said(&mut link, &paired).await;
                return;
            }
            Heard::NotPaired(why) => {
                let _ = said(&mut link, &HomeSays::NotPaired { why: why.into() }).await;
                return;
            }
        }
        tokio::select! {
            changed = spent.heard.changed() => {
                if changed.is_err() {
                    return;
                }
            }
            // A phone that waits says nothing: it went away, or does not speak this.
            _ = link.heard() => return,
            () = tokio::time::sleep_until(spent.until) => {
                // Looked at, so it ends as one that ran out, and its phone is told.
                let _ = pairing.now();
            }
        }
    }
}

struct EndsWithIt<'a> {
    hosting: &'a Hosting,
    route: &'a Route,
    number: u64,
}

impl Drop for EndsWithIt<'_> {
    fn drop(&mut self) {
        // Nothing, where it ended another way already.
        self.route
            .pairing()
            .left(self.number, PairingEnded::PhoneLeft);
        self.route.look_again();
        self.hosting.phones_changed();
    }
}

async fn said<S>(link: &mut Handshaken<S>, what: &HomeSays) -> Result<(), LinkRefused>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let words = serde_json::to_vec(what).unwrap_or_default();
    link.say(&words).await
}

/// What the phone says of itself, as the record it would have; or why it is refused.
async fn introduction<S>(
    hosting: &Hosting,
    route: &Route,
    link: &mut Handshaken<S>,
) -> Result<Result<Introduced, &'static str>, LinkRefused>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let words = link.heard().await?;
    Ok(read(route, link, &words, hosting.phones_clock()))
}

fn read<S>(
    route: &Route,
    link: &Handshaken<S>,
    words: &[u8],
    now: u64,
) -> Result<Introduced, &'static str>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let said: Introduction = serde_json::from_slice(words).map_err(|_| NOT_UNDERSTOOD)?;
    if said.app.chars().count() > MOST_APP_CHARS {
        return Err(NOT_UNDERSTOOD);
    }
    // Each key signs this handshake, so a phone brings no key it does not hold.
    let proved = |key: &str, signature: &str, bytes: &[u8]| {
        let key = PhoneKey::read(&from_hex(key)?)?;
        key.signed(bytes, &from_hex(signature)?)
            .then(|| hex(&key.written()))
    };
    let device_key = proved(
        &said.device_key,
        &said.device_signature,
        &signed::pairing_device_bytes(link.hash()),
    )
    .ok_or(NOT_ITS_KEYS)?;
    let signing_key = || {
        proved(
            &said.signing_key,
            &said.signing_signature,
            &signed::pairing_signing_bytes(link.hash()),
        )
        // One key for both would let a link's key, which needs no unlock, sign an action.
        .filter(|key| *key != device_key)
        .ok_or(NOT_ITS_KEYS)
    };
    let approves = match said.approves {
        Some(BringsKey::ApprovalKey { unlock }) => HeldKey::ApprovalKey {
            key: signing_key()?,
            unlock,
        },
        None => return Err(NAMES_NO_KIND),
        Some(BringsKey::Nothing {}) if said.signing_key.is_empty() => HeldKey::Nothing {},
        Some(BringsKey::Nothing {}) => return Err(NOT_UNDERSTOOD),
    };
    if let Some(old) = &said.replaces {
        let bytes = signed::replaces_bytes(link.hash(), &old.device);
        let proved = from_hex(&old.signature)
            .is_some_and(|der| route.phones().was(&old.device, &bytes, &der));
        if !proved {
            return Err(NOT_THE_PHONE_IT_WAS);
        }
    }
    let link_key = link.key();
    if route.is_anothers(&link_key) {
        return Err(ANOTHERS_KEY);
    }
    let record = PhoneRecord {
        device: ulid::Ulid::generate().to_string(),
        name: name_kept(&said.name, |line| route.unhidden(line)),
        link_key: hex(link_key.as_bytes()),
        device_key,
        approves,
        waiting: None,
        gave: Gave::default(),
        paired_at: now,
        last_seen: None,
    };
    if route.phones().holds_a_key_of(&record) {
        return Err(PAIRED_ALREADY);
    }
    Ok(Introduced {
        record,
        replaces: said.replaces.map(|old| old.device),
    })
}
