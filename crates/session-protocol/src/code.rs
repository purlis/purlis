// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Code over the link** (1.34, #2046, ADR 0078 §7): a repository's history moves between the
//! desktop and a runner as a git bundle, git's own file of a pack and the refs it carries, on a
//! stream of the link of its own.
//!
//! **The host opens the stream, as it opens a view.** A client asks with `take_code` (the client
//! writes a bundle into the runner's repository) or `give_code` (the host writes a bundle of its
//! branches back), naming a transfer number of its own; the host opens a stream that starts with
//! [`Header`], [`CODE`] and that number, so the client knows which of its transfers it is. Then
//! the bundle's bytes follow, in the direction the command says, and the stream is shut for
//! writing once they are all there. A relaying host joins the stream to one on its client's link
//! under the same header, byte for byte both ways, as it joins a view.
//!
//! **A bundle is held to [`MOST_BUNDLE_BYTES`]** on either end: one larger is not read past that,
//! and the transfer is refused in a sentence.
//!
//! **What a bundle may carry is the host's to check, never the stream's.** This module says how
//! the bytes move; which refs a host takes from a bundle, and where, is the binary's (`purlis
//! serve`'s, from `purlis_core::codelink`), and so is every git call.

use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt};

use crate::link::LinkError;
pub use crate::steps::Moved;

/// What opens a code stream (1.34). A view's opens with [`crate::view::VIEW`].
pub const CODE: u8 = 0x02;

/// The most bytes one bundle may be (1.34): a gibibyte, far past a repository a chat works in,
/// and small enough that a transfer cut off at it says so rather than filling a disk.
pub const MOST_BUNDLE_BYTES: u64 = 1024 * 1024 * 1024;

/// **The most bytes a client may hold a bundle it sends to** (`CodeHeld`, 1.65, spec #4275): a
/// host takes a higher ask at this. A bundle goes to a file on the host's disk, so this is what
/// one send may ask of that disk.
pub const HIGHEST_BUNDLE_BYTES: u64 = 64 * 1024 * 1024 * 1024;

/// **The longest a client may give a transfer it sends** (`CodeHeld`, 1.65, spec #4275): half a
/// day, so a client that asks more has a host give up all the same.
pub const LONGEST_TRANSFER_SECS: u64 = 12 * 60 * 60;

/// **The client's name for one send of code** (1.114, #9353): 128 bits drawn at random by the
/// client, the same however often the send is tried again. A runner keeps what an ended send
/// brought under it, so it is what a resume and a drop name.
///
/// On the wire it is 32 lowercase hex digits and nothing else, so it is safe as a file's name. A
/// string, not a number: a tagged command is read through a buffer that holds no 128-bit number.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct SendId(pub u128);

impl SendId {
    /// A new one, drawn from the system's randomness.
    pub fn random() -> std::io::Result<SendId> {
        let mut bytes = [0u8; 16];
        getrandom::fill(&mut bytes).map_err(std::io::Error::other)?;
        Ok(SendId(u128::from_be_bytes(bytes)))
    }
}

impl std::fmt::Display for SendId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:032x}", self.0)
    }
}

impl std::fmt::Debug for SendId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SendId({self})")
    }
}

/// **A number up to 64 bits is written as a number**, the form of 1.110 to 1.112, whose recorded
/// frames this build still reads and writes; every other is 32 lowercase hex digits.
impl serde::Serialize for SendId {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        match u64::try_from(self.0) {
            Ok(small) => to.serialize_u64(small),
            Err(_) => to.collect_str(self),
        }
    }
}

impl<'de> serde::Deserialize<'de> for SendId {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<SendId, D::Error> {
        from.deserialize_any(SendIdRead)
    }
}

struct SendIdRead;

impl serde::de::Visitor<'_> for SendIdRead {
    type Value = SendId;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a send's id: 32 lowercase hex digits, or a number")
    }

    fn visit_u64<E: serde::de::Error>(self, id: u64) -> Result<SendId, E> {
        Ok(SendId(id.into()))
    }

    fn visit_str<E: serde::de::Error>(self, text: &str) -> Result<SendId, E> {
        let hex = text.len() == 32 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        hex.then(|| u128::from_str_radix(text, 16).ok().map(SendId))
            .flatten()
            .ok_or_else(|| E::invalid_value(serde::de::Unexpected::Str(text), &self))
    }
}

/// **A bundle's SHA-256, or a part of one's** (1.114, #9353): 64 lowercase hex digits on the
/// wire and nothing else.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct BundleSha256(pub [u8; 32]);

impl std::fmt::Display for BundleSha256 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

impl std::fmt::Debug for BundleSha256 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "BundleSha256({self})")
    }
}

impl serde::Serialize for BundleSha256 {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.collect_str(self)
    }
}

impl<'de> serde::Deserialize<'de> for BundleSha256 {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<BundleSha256, D::Error> {
        let text = <std::borrow::Cow<'de, str>>::deserialize(from)?;
        let not = || serde::de::Error::custom("a SHA-256 is 64 lowercase hex digits");
        if text.len() != 64 || !text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            return Err(not());
        }
        let mut bytes = [0u8; 32];
        for (byte, pair) in bytes.iter_mut().zip(text.as_bytes().as_chunks::<2>().0) {
            let pair = std::str::from_utf8(pair).map_err(|_| not())?;
            *byte = u8::from_str_radix(pair, 16).map_err(|_| not())?;
        }
        Ok(BundleSha256(bytes))
    }
}

/// What a code stream opens with: [`CODE`], then the client's number for the transfer, a
/// big-endian `u64`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    /// The number the client named the transfer by in its `take_code` or `give_code`.
    pub transfer: u64,
}

impl Header {
    /// How long a header is on the wire.
    pub const LEN: usize = 9;

    /// The header as it is written.
    pub fn to_bytes(&self) -> [u8; Header::LEN] {
        let mut bytes = [0u8; Header::LEN];
        bytes[0] = CODE;
        bytes[1..].copy_from_slice(&self.transfer.to_be_bytes());
        bytes
    }

    /// The rest of a code stream's header, once its first byte, [`CODE`], has been read.
    pub async fn read_after_kind<R: AsyncRead + Unpin>(input: &mut R) -> Result<Header, LinkError> {
        Ok(Header {
            transfer: input.read_u64().await?,
        })
    }
}

/// Why a bundle could not be read whole.
#[derive(Debug, thiserror::Error)]
pub enum Unread {
    /// It is larger than [`MOST_BUNDLE_BYTES`], or than the bound the reader was given.
    #[error(
        "the bundle is larger than {most} bytes, the most one transfer carries, so it was not \
         taken"
    )]
    TooLarge { most: u64 },
    /// Nothing of it moved for `quiet`, after `after` bytes had (#3070), going `direction`.
    #[error("{}", stalled_said(*direction, *after, *quiet))]
    Stalled {
        after: u64,
        quiet: Duration,
        direction: Direction,
    },
    #[error("the bundle's stream broke: {0}")]
    Io(#[from] std::io::Error),
}

/// Copy a bundle from `input` into `output` until `input` ends, refusing it once it passes
/// `most` bytes. Answers how many bytes it copied.
pub async fn copy_held_to<R, W>(input: &mut R, output: &mut W, most: u64) -> Result<u64, Unread>
where
    R: AsyncRead + Unpin,
    W: tokio::io::AsyncWrite + Unpin,
{
    // One byte past the bound is read, so a bundle exactly at it is taken and one past it is not.
    let mut held = input.take(most.saturating_add(1));
    let copied = tokio::io::copy(&mut held, output).await?;
    if copied > most {
        return Err(Unread::TooLarge { most });
    }
    Ok(copied)
}

/// **How long a send may go with nothing moving before it is given up as stalled** (#3070):
/// #7187's rule that nothing on the remote path is silent for longer than half a minute.
///
/// **Measured, 2026-12-01** (`runnercode::tests::a_large_first_send_is_measured`, debug build,
/// in-process through the window's host and its relay, real git at both ends): a first send of
/// 400 MiB that does not compress took 40 s in all (8 s of `git bundle`, 3 s of the runner's
/// take), and 800 MiB 79 s (18 s, 5 s); sampled every 50 ms, no byte stopped moving mid-send in
/// either. A send that keeps moving runs to the pool's longest code send, whose 10 minutes hold
/// 1 GiB at the half a second a MiB measured through `docker exec` on CI (`poollimits`).
///
/// **Its floor: a link slower than about 4 KiB a second is cut as stalled.** Yamux gives a stream
/// more window only once half of its window is read, so a sender waits on each half of it; at
/// under 128 KiB in 30 seconds (about 4.3 KiB/s) a live but slow link waits past this bound and
/// the send ends. No link a runner is reached over runs that slow; a bound on each write is kept
/// so a dead one ends. That holds while the stream's window is 256 KiB. Once Yamux has grown it,
/// on a fast link or on a slow one whose buffers make its round trip read long, a send waits on
/// more between grants and its floor is higher: [`crate::link::ROOM_FOR_WINDOWS_TO_GROW`] says
/// how much (#9627).
pub const STALLS_AFTER: Duration = Duration::from_secs(30);

/// **Which way a bundle goes** (#8497): sent to a runner, or fetched back from one. Only its
/// words differ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// To the runner: a start's code, or a move's.
    Send,
    /// Back from the runner: its code, a moving chat's work or its conversation.
    Fetch,
}

/// What a bundle that stalled going `direction` says.
fn stalled_said(direction: Direction, after: u64, quiet: Duration) -> String {
    let (what, moved) = match direction {
        Direction::Send => ("the code send", "moved"),
        Direction::Fetch => ("the fetch from the runner", "came"),
    };
    format!(
        "{what} stalled: nothing {moved} for {} seconds, after {} of it, so it was given up",
        quiet.as_secs(),
        mib_said(after)
    )
}

/// [`copy_held_to`], counting each byte into `moved` as it goes, and given up as
/// [`Unread::Stalled`] once nothing has moved for `stalls_after` (#3070).
pub async fn copy_moving<R, W>(
    input: &mut R,
    output: &mut W,
    most: u64,
    stalls_after: Duration,
    moved: &Moved,
) -> Result<u64, Unread>
where
    R: AsyncRead + Unpin,
    W: tokio::io::AsyncWrite + Unpin,
{
    copy_stalling(input, output, most, stalls_after, moved, Direction::Send).await
}

/// [`copy_moving`] going `direction`: a fetch's first read waits without a stall bound.
async fn copy_stalling<R, W>(
    input: &mut R,
    output: &mut W,
    most: u64,
    stalls_after: Duration,
    moved: &Moved,
    direction: Direction,
) -> Result<u64, Unread>
where
    R: AsyncRead + Unpin,
    W: tokio::io::AsyncWrite + Unpin,
{
    use tokio::io::AsyncWriteExt;
    let stalled = |after: u64| Unread::Stalled {
        after,
        quiet: stalls_after,
        direction,
    };
    let mut buffer = vec![0u8; 64 * 1024];
    let mut copied: u64 = 0;
    let mut begun = direction == Direction::Send;
    loop {
        // Each read and each write is one wait: a byte moving either way starts it again.
        let reading = input.read(&mut buffer);
        let read = if begun {
            tokio::time::timeout(stalls_after, reading)
                .await
                .map_err(|_| stalled(copied))??
        } else {
            // A fetch's runner bundles before its first byte (#8497).
            reading.await?
        };
        begun = true;
        if read == 0 {
            break;
        }
        // One byte past the bound is refused, so a bundle exactly at it is taken.
        if copied.saturating_add(read as u64) > most {
            return Err(Unread::TooLarge { most });
        }
        let mut written = 0;
        while written < read {
            let wrote = tokio::time::timeout(stalls_after, output.write(&buffer[written..read]))
                .await
                .map_err(|_| stalled(copied))??;
            if wrote == 0 {
                return Err(Unread::Io(std::io::ErrorKind::WriteZero.into()));
            }
            written += wrote;
            copied += wrote as u64;
            moved.add(wrote as u64);
        }
    }
    tokio::time::timeout(stalls_after, output.flush())
        .await
        .map_err(|_| stalled(copied))??;
    Ok(copied)
}

/// **A fetch back from a runner, given up once nothing comes for `stalls_after` after its first
/// byte** (#8497): [`copy_held_to`], whose first byte is waited for without a stall bound. The
/// runner opens the stream and then bundles, so a large repository's first byte may come long
/// after the stream opened; what bounds that wait is the fetch's whole time.
pub async fn copy_fetched<R, W>(
    input: &mut R,
    output: &mut W,
    most: u64,
    stalls_after: Duration,
) -> Result<u64, Unread>
where
    R: AsyncRead + Unpin,
    W: tokio::io::AsyncWrite + Unpin,
{
    copy_stalling(
        input,
        output,
        most,
        stalls_after,
        &Moved::default(),
        Direction::Fetch,
    )
    .await
}

/// `bytes`, as a person reads a size.
fn mib_said(bytes: u64) -> String {
    if bytes < 1 << 20 {
        format!("{} KiB", bytes.div_ceil(1 << 10))
    } else {
        format!("{} MiB", bytes >> 20)
    }
}

#[cfg(test)]
mod tests;
