// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! One request, from the chat's client to the forge and back.
//!
//! The listener reads a request ([`http`]), builds the [`RequestHead`] the proxy's core decides
//! (the host is the one the chat asked for: `github.localhost`'s alias on the unix socket, the
//! `CONNECT` target inside TLS), and asks [`ForgeProxy::handle`]. A refusal is answered `403`; an
//! allowed request goes to the [`Upstream`] with the address and headers **the core built**, never
//! the chat's, and the answer is read ([`scrub`]) before it reaches the chat.
//!
//! **Redirects are never followed with a credential.** On `gh`'s plain socket the client cannot
//! reach a storage host itself, so a redirect to a download host (a release asset, an archive) is
//! followed **once, anonymously**, and its answer streamed; a redirect to the recorded host is
//! written again for the chat; any other is answered `502`. Inside TLS the chat follows a redirect
//! to a download host itself (it is tunnelled), and one to a recorded host is its own request.
//! A job's artifacts on gitlab.com, which `glab` fetches inside TLS, are the exception: followed
//! here, once and anonymously, from the one bucket GitLab names (ADR 0128, amended 2026-11-22).
//!
//! **Bodies.** A response streams in a bounded window. A request body is held (a JSON body up to
//! [`Limits::body`](super::Limits::body), a push up to [`Limits::push`](super::Limits::push)): the
//! core decides on a push's ref commands before one byte of it reaches the forge, and a chunked
//! body is sent on with the length it turned out to have.

use std::io::{self, Read, Write};
use std::time::Instant;

use url::Url;

use super::super::{
    BodyNeed, Class, CredentialRefused, Forwarded, Inbound, Kind, Outcome, Refusal, RequestHead,
    follows_gitlab_ci_storage, is_ci_storage_host, is_download_host, malformed_because,
};
use super::gitsay;
use super::http::{
    BodyError, Framed, Framing, Head, HeadError, finish_chunks, framing_of, message, write_answer,
    write_chunk, write_head,
};
use super::http::{Gated, Scope, within};
use super::lfs;
use super::scrub::{
    ChatSide, Scanner, advertised_branches, is_dropped_header, is_text, push_fully_accepted,
};
use super::upstream::{UpstreamRequest, UpstreamResponse};
use super::{PushRead, PushUpdate, PushVerdict, Wiring};
use crate::forge::mergeending::{MOST_READ, MergeEnding};
use crate::forge::proxy::git;
use crate::forge::proxy::{framing_is_unambiguous, header_names_are_plain, normal};

/// Where a request arrived.
pub(crate) enum Route<'a> {
    /// Plain HTTP on the chat's unix socket: `gh`, naming the forge by `Host`.
    Plain,
    /// Inside TLS the proxy terminated for the `CONNECT` target.
    Tls { host: &'a str, port: u16 },
}

/// Serve one request on `stream` and close it. Nothing here panics on what a client sends, and an
/// I/O error only ends the connection.
pub(crate) fn serve_one<S: Read + Write>(wiring: &Wiring, stream: S, route: &Route<'_>) {
    // The whole request and the answer's head are bounded by the total; a streaming answer is
    // bounded by its progress instead (see `answer`), so a long clone is not cut.
    let _scope = Scope::new(wiring.limits.total);
    let mut framed = Framed::new(Gated(stream)).with_deadline(Instant::now() + wiring.limits.total);
    let _ = serve(wiring, &mut framed, route);
}

fn serve<S: Read + Write>(w: &Wiring, framed: &mut Framed<S>, route: &Route<'_>) -> io::Result<()> {
    let head = match framed.read_head(w.limits.head) {
        Ok(head) => head,
        Err(HeadError::Closed | HeadError::Io) => return Ok(()),
        Err(HeadError::TooLarge) => {
            return write_answer(
                &mut framed.stream,
                400,
                &message("the request is too large"),
            );
        }
        Err(HeadError::Malformed) => {
            return write_answer(
                &mut framed.stream,
                400,
                &message("not a request purlis reads"),
            );
        }
    };
    let Head {
        method,
        target,
        mut headers,
    } = head;

    // A storage address the listener handed the chat in an LFS batch: fetched here, for it.
    if let Route::Tls { host, port } = route
        && method.eq_ignore_ascii_case("GET")
        && let Some(token) = target.strip_prefix(lfs::PATH_PREFIX)
    {
        let asked = RequestHead::new("GET", host, *port, &target);
        return serve_storage(w, &mut framed.stream, &asked, token, &headers);
    }

    // Where it is for.
    let (rh, alias) = match route {
        Route::Tls { host, port } => (RequestHead::new(&method, host, *port, &target), None),
        Route::Plain => {
            // Only the chat's `gh` speaks on this door, and its socket transport sends an
            // `https://` address it follows (a run's `jobs_url`) as plain HTTP with that address's
            // `Host`, port left out: for one of the chat's GitHub API hosts, the port it means is
            // 443 (#7679). Any other host without a port is port 80, which no repo is on. A port
            // said out loud is that port.
            let (host, port) = plain_host(&headers);
            let port = port.unwrap_or(if w.proxy.is_github_api_host(&w.chat, &host) {
                443
            } else {
                80
            });
            // Only a GitHub host of the chat's is read on this door (#7689): any other, with a
            // port or without, is refused here, as the TLS door would refuse a host the chat
            // has no repo on. A `Host` that cannot be read is left to be refused as malformed, and
            // a pinned forge's to be refused with the pin's own sentence.
            let elsewhere = !host.is_empty()
                && !w.proxy.is_github_place(&w.chat, &host, port)
                && !w.proxy.pinned(&host, port);
            let only_gh = elsewhere.then_some(Err(Refusal::HostNotAllowed));
            match w.proxy.github_alias(&w.chat, &host).or(only_gh) {
                Some(Ok(alias)) => {
                    let value = if alias.port == 443 {
                        alias.host.clone()
                    } else {
                        format!("{}:{}", alias.host, alias.port)
                    };
                    headers.retain(|(n, _)| normal(n) != "host");
                    headers.push(("Host".to_string(), value));
                    let mapped = alias.target(&target);
                    (
                        RequestHead::new(&method, &alias.host, alias.port, &mapped),
                        Some(alias),
                    )
                }
                Some(Err(refusal)) => {
                    let asked = RequestHead::new(&method, &host, port, &target);
                    w.proxy.note_refused(&w.chat, &asked, refusal);
                    let said = (refusal == Refusal::Pinned)
                        .then(|| w.proxy.alias_pin_said(&w.chat, &host));
                    if git_refused(&mut framed.stream, &method, &target, &[], refusal, &said)? {
                        return Ok(());
                    }
                    return refused_saying(&mut framed.stream, refusal, said);
                }
                None => (RequestHead::new(&method, &host, port, &target), None),
            }
        }
    };

    // Its body, if the head is one the core will read at all.
    let clean = framing_is_unambiguous(&headers) && header_names_are_plain(&headers);
    let need = w.proxy.body_need(&rh);
    let limit = match need {
        BodyNeed::PushCommands => w.limits.push,
        _ => w.limits.body,
    };
    let mut body = Vec::new();
    if clean {
        let framing = framing_of(&headers);
        if framing != Framing::None && expects_continue(&headers) {
            framed.stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n")?;
            framed.stream.flush()?;
        }
        match framed.read_body(framing, limit) {
            Ok(read) => body = read,
            Err(BodyError::TooLarge) => {
                return write_answer(
                    &mut framed.stream,
                    413,
                    &message("the request body is larger than purlis carries"),
                );
            }
            Err(BodyError::Malformed) => {
                return write_answer(&mut framed.stream, 400, &message("not a body purlis reads"));
            }
            Err(BodyError::Io) => return Ok(()),
        }
    }
    headers.retain(|(n, _)| normal(n) != "expect");
    if let Some(observer) = &w.observe {
        observer.request(&rh, &body);
    }

    let inbound = Inbound {
        head: &rh,
        headers: &headers,
        body: &body,
    };
    let (outcome, none_said) = w.proxy.handle_told(&w.chat, &inbound);
    match outcome {
        Outcome::Refused(refusal) => {
            // The pin's own sentence, why this request had no sign-in (#9840), or what was
            // blocked and why (#7779).
            let said = if refusal == Refusal::Pinned {
                Some(w.proxy.pin_said(&rh.host, rh.port))
            } else if refusal == Refusal::NoCredential {
                w.proxy.no_sign_in_said(&w.chat, &headers, none_said)
            } else {
                w.proxy.refused_said(&w.chat, &rh, &headers, refusal)
            };
            if git_refused(
                &mut framed.stream,
                &rh.method,
                &rh.target,
                &body,
                refusal,
                &said,
            )? {
                return Ok(());
            }
            // A malformed request is told which check it failed (#7679).
            let said = said.or_else(|| {
                (refusal == Refusal::MalformedRequest).then(|| {
                    format!(
                        "purlis refused this request: MalformedRequest: {}",
                        malformed_because(&inbound)
                    )
                })
            });
            refused_saying(&mut framed.stream, refusal, said)
        }
        // A held act (slice F2): the ask is raised, and the chat is told its number and that
        // nothing was sent. The act itself waits for the person's press.
        Outcome::Held(held) => {
            // On a native SSH host the person is asked on their desktop (#10267).
            let desk = w
                .desk
                .as_ref()
                .filter(|desk| desk.is_asked_there(&held.said));
            // A push held for its branch has not met this machine's gate, which reads what it would
            // publish: the desktop is never handed one the gate refuses, since the person's yes
            // there sends it on.
            if desk.is_some()
                && let Some(Err(why)) = held_push_checked(w, &rh, &body)
            {
                return gate_refused(&mut framed.stream, &rh.target, &body, &why);
            }
            let said = match desk.map(|desk| desk.carry(&rh, &headers, &body)) {
                Some(Ok(answer)) => return handed_back(&mut framed.stream, &answer),
                Some(Err(why)) => why,
                None => held.said,
            };
            if git_refused(
                &mut framed.stream,
                &rh.method,
                &rh.target,
                &body,
                held.refusal,
                &Some(said.clone()),
            )? {
                return Ok(());
            }
            write_answer(&mut framed.stream, 403, &message(&said))
        }
        Outcome::Forward(forwarded) => {
            // A push is checked for CI files before any of it goes on (ADR 0128 D8.3): the
            // listener forwards only what the gate lets through.
            // git's probe ahead of a large push names no ref and holds no object: there is nothing
            // for the gate to read, and the push it announces is checked when it comes (#7878).
            if forwarded.class == Class::GitPush && !git::is_probe(&body) {
                let Some(push) = read_push(&forwarded, rh.port, &body) else {
                    return gate_refused(
                        &mut framed.stream,
                        &rh.target,
                        &body,
                        "purlis could not read this push, so it was not sent",
                    );
                };
                match w.push.check(&w.chat, &push) {
                    PushVerdict::Forward => {}
                    PushVerdict::OnTheDesktop => {
                        let handed = w.desk.as_ref().map_or_else(
                            || Err("purlis did not send this push: it needs the person's yes, and nobody can be asked here".to_owned()),
                            |desk| desk.carry(&rh, &headers, &body),
                        );
                        return match handed {
                            Ok(answer) => handed_back(&mut framed.stream, &answer),
                            Err(why) => gate_refused(&mut framed.stream, &rh.target, &body, &why),
                        };
                    }
                    PushVerdict::Refuse(why) | PushVerdict::Held(why) => {
                        return gate_refused(&mut framed.stream, &rh.target, &body, &why);
                    }
                }
            }
            let hosts = w.proxy.terminable_hosts(&w.chat);
            let side = ChatSide {
                hosts: &hosts,
                socket: matches!(route, Route::Plain),
                alias: alias.as_ref(),
            };
            let chat = ChatRequest {
                head: &rh,
                headers: &headers,
            };
            forward(w, &mut framed.stream, &chat, forwarded, body, &side)
        }
    }
}

/// A push's commands and pack, read from the body of its `git-receive-pack` request, or `None`
/// where it is not pkt-lines the way git sends them.
fn read_push(forwarded: &Forwarded, port: u16, body: &[u8]) -> Option<PushRead> {
    read_push_to(
        &forwarded.host,
        port,
        &forwarded.repo,
        &forwarded.fast_forward_only,
        body,
    )
}

/// **What this machine's gate says of a push that was held before it met the gate** (#10267):
/// `None` for a request that is no push, `Err` with why it is not sent. A push of CI files is no
/// refusal: the desktop it goes to asks for those too.
fn held_push_checked(w: &Wiring, rh: &RequestHead, body: &[u8]) -> Option<Result<(), String>> {
    if gitsay::call_of(&rh.method, &rh.target) != Some(gitsay::Call::ReceivePack) {
        return None;
    }
    let path = rh.target.split('?').next().unwrap_or_default();
    let repo = path
        .trim_start_matches('/')
        .strip_suffix("/git-receive-pack")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let repo = repo.strip_suffix(".git").unwrap_or(&repo);
    let Some(push) = read_push_to(&rh.host, rh.port, repo, &[], body) else {
        return Some(Err(
            "purlis could not read this push, so it was not sent".to_owned()
        ));
    };
    Some(match w.push.check(&w.chat, &push) {
        PushVerdict::Forward | PushVerdict::OnTheDesktop => Ok(()),
        PushVerdict::Refuse(why) | PushVerdict::Held(why) => Err(why),
    })
}

fn read_push_to(
    host: &str,
    port: u16,
    repo: &str,
    only_forward: &[String],
    body: &[u8],
) -> Option<PushRead> {
    let mut at = 0;
    let mut updates = Vec::new();
    loop {
        let len = std::str::from_utf8(body.get(at..at + 4)?)
            .ok()
            .filter(|hex| hex.bytes().all(|b| b.is_ascii_hexdigit()))
            .and_then(|hex| usize::from_str_radix(hex, 16).ok())?;
        if len == 0 {
            at += 4;
            break;
        }
        if len < 4 {
            return None;
        }
        let payload = body.get(at + 4..at + len)?;
        at += len;
        let line = payload.split(|b| *b == 0).next()?;
        let line = std::str::from_utf8(line).ok()?;
        let line = line.strip_suffix('\n').unwrap_or(line);
        if line.starts_with("shallow ") {
            continue;
        }
        let mut parts = line.split(' ');
        let (Some(old), Some(new), Some(name), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return None;
        };
        // A commit id is forty hex digits (sixty-four in a SHA-256 repository), nothing else: a
        // gate compares these with what it read, so a shorter or odd word is not a push it reads.
        if !is_object_id(old) || !is_object_id(new) {
            return None;
        }
        let fast_forward_only = name
            .strip_prefix("refs/heads/")
            .is_some_and(|branch| only_forward.iter().any(|b| b == branch));
        updates.push(PushUpdate {
            old: old.to_owned(),
            new: new.to_owned(),
            name: name.to_owned(),
            fast_forward_only,
        });
    }
    if updates.is_empty() {
        return None;
    }
    Some(PushRead {
        host: host.to_owned(),
        port,
        repo: repo.to_owned(),
        updates,
        pack: body.get(at..)?.to_vec(),
    })
}

/// Forty or sixty-four hex digits.
fn is_object_id(word: &str) -> bool {
    matches!(word.len(), 40 | 64) && word.bytes().all(|b| b.is_ascii_hexdigit())
}

/// **A refused push or advertisement, answered in git's own words** ([`gitsay`]): whether it
/// was, for the caller to answer anything else as it did. `said` is the sentence purlis already
/// tells the chat (a pin's, a held act's), used in place of the refusal's own.
fn git_refused<W: Write>(
    out: &mut W,
    method: &str,
    target: &str,
    body: &[u8],
    refusal: Refusal,
    said: &Option<String>,
) -> io::Result<bool> {
    // A request with no credential is challenged, so that git asks its helper (below).
    if refusal == Refusal::NoSentinel {
        return Ok(false);
    }
    let Some(call) = gitsay::call_of(method, target) else {
        return Ok(false);
    };
    let reason = said
        .as_deref()
        .unwrap_or_else(|| gitsay::reason_for(refusal));
    gitsay::answer(out, &call, body, reason)
}

/// **A push the gate refused or held, answered in git's own words** (#7486): `200` with a
/// report-status naming `why` for each ref, which git prints as `! [remote rejected] <ref>
/// (<why>)` and exits non-zero on; for a push whose refs cannot be repeated, `why` in its unpack
/// status (#7878).
fn gate_refused<W: Write>(out: &mut W, target: &str, body: &[u8], why: &str) -> io::Result<()> {
    if gitsay::call_of("POST", target) == Some(gitsay::Call::ReceivePack)
        && gitsay::answer(out, &gitsay::Call::ReceivePack, body, why)?
    {
        return Ok(());
    }
    write_answer(out, 403, &message(why))
}

/// The desktop's answer to a request it was handed ([`super::Desk`]), as it gave it.
fn handed_back<W: Write>(out: &mut W, answer: &[u8]) -> io::Result<()> {
    out.write_all(answer)?;
    out.flush()
}

fn refused<W: Write>(out: &mut W, refusal: Refusal) -> io::Result<()> {
    refused_saying(out, refusal, None)
}

/// [`refused`], with the refusal's own sentence where it has one: the pin's (who set it, and that
/// signing in does not change it, [`ForgeProxy::pin_said`]), the check a malformed request
/// failed, or what was blocked and why ([`ForgeProxy::refused_said`]).
fn refused_saying<W: Write>(out: &mut W, refusal: Refusal, said: Option<String>) -> io::Result<()> {
    // A credential that is renewing is the forge's side not ready, not a refusal of the chat's.
    if let (Refusal::CredentialRenewing, Some(said)) = (refusal, &said) {
        return write_answer(out, 503, &message(said));
    }
    if let (false, Some(said)) = (refusal == Refusal::NoSentinel, &said) {
        return write_answer(out, 403, &message(said));
    }
    // A request with no credential at all is **challenged**, not refused outright: `git` sends its
    // first request with none and asks its credential helper (which answers the sentinel) only when
    // it is told to by a `401`. A wrong credential, or any other refusal, stays `403`.
    if refusal == Refusal::NoSentinel {
        let body = message("purlis needs this chat's credential for this request: NoSentinel");
        let headers = vec![
            ("Content-Type".to_string(), "application/json".to_string()),
            ("Content-Length".to_string(), body.len().to_string()),
            (
                "WWW-Authenticate".to_string(),
                "Basic realm=\"purlis\", charset=\"UTF-8\"".to_string(),
            ),
        ];
        write_head(out, 401, &headers)?;
        out.write_all(body.as_bytes())?;
        return out.flush();
    }
    write_answer(
        out,
        403,
        &message(&match refusal.advice() {
            Some(advice) => format!("purlis refused this request: {refusal:?}; {advice}"),
            None => format!("purlis refused this request: {refusal:?}"),
        }),
    )
}

/// The host and port a plain request names in its `Host`. A request with none, or two, names
/// nothing, and the core refuses the empty host it is given.
fn plain_host(headers: &[(String, String)]) -> (String, Option<u16>) {
    let mut values = headers
        .iter()
        .filter(|(n, _)| normal(n) == "host")
        .map(|(_, v)| v.trim());
    let (Some(value), None) = (values.next(), values.next()) else {
        return (String::new(), None);
    };
    match value.rsplit_once(':') {
        Some((host, port)) => match port.parse::<u16>() {
            Ok(port) => (host.to_string(), Some(port)),
            Err(_) => (String::new(), None),
        },
        None => (value.to_string(), None),
    }
}

fn expects_continue(headers: &[(String, String)]) -> bool {
    headers
        .iter()
        .any(|(n, v)| normal(n) == "expect" && v.eq_ignore_ascii_case("100-continue"))
}

fn header<'a>(headers: &'a [(String, String)], wanted: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(n, _)| normal(n) == wanted)
        .map(|(_, v)| v.as_str())
}

/// Headers of the request that go to the forge: those the core built, less what belongs to the
/// connection or to a protocol the listener does not carry on.
fn upstream_headers(headers: &[(String, String)]) -> Vec<(String, String)> {
    headers
        .iter()
        .filter(|(n, _)| {
            !matches!(
                normal(n).as_str(),
                "host"
                    | "connection"
                    | "keep-alive"
                    | "proxy-connection"
                    | "te"
                    | "trailer"
                    | "upgrade"
                    | "expect"
                    | "accept-encoding"
                    | "content-length"
                    | "transfer-encoding"
            )
        })
        .cloned()
        .collect()
}

fn forward<W: Write>(
    w: &Wiring,
    out: &mut W,
    chat: &ChatRequest<'_>,
    mut forwarded: Forwarded,
    chat_body: Vec<u8>,
    side: &ChatSide<'_>,
) -> io::Result<()> {
    let rh = chat.head;
    // The one copy of a body that goes upstream is moved, not cloned, except to send a
    // credentialed request again after a `401` (#8025): the chat's own body is kept for that,
    // cloned only where it is what goes upstream, and only when it is small. Of a larger one the
    // start is kept, so a push's refusal still names its refs in git's own words.
    let (body, kept) = match forwarded.body.take() {
        Some(canonical) if forwarded.credentialed => (canonical, Kept::Whole(chat_body)),
        Some(canonical) => (canonical, Kept::Nothing),
        None if !forwarded.credentialed => (chat_body, Kept::Nothing),
        None if chat_body.len() <= MOST_RESENT => (chat_body.clone(), Kept::Whole(chat_body)),
        None => {
            let start = chat_body[..MOST_WORDED].to_vec();
            (chat_body, Kept::Start(start))
        }
    };
    match send(w, rh, &forwarded, body) {
        Ok(response) if response.status == 401 && forwarded.credentialed => {
            drop(response);
            again(w, out, chat, &forwarded, kept, side)
        }
        Ok(response) => {
            let response = ended(w, &forwarded, response);
            answer(w, out, rh, &forwarded, response, side, false)
        }
        Err(e) => could_not_reach(w, out, &forwarded, &e),
    }
}

/// **The forge's answer to `forwarded`, on its way to the chat** (#10662). What became of a carried
/// merge is read from it and recorded here, before the chat is written a byte, so a chat that has
/// hung up loses nothing. The answer itself is passed on whole.
fn ended(w: &Wiring, forwarded: &Forwarded, mut response: UpstreamResponse) -> UpstreamResponse {
    if !forwarded.is_carried_merge() {
        return response;
    }
    let mut start = Vec::new();
    let read = response
        .body
        .by_ref()
        .take(MOST_READ as u64 + 1)
        .read_to_end(&mut start);
    let whole = (read.is_ok() && start.len() <= MOST_READ).then_some(start.as_slice());
    let ending = forwarded.merge_ending(response.status, whole);
    w.proxy.merge_answered(&w.chat, forwarded, &ending);
    let rest: Box<dyn Read + Send> = match read {
        Ok(_) => response.body,
        Err(why) => Box::new(Broken(Some(why))),
    };
    UpstreamResponse {
        body: Box::new(io::Cursor::new(start).chain(rest)),
        ..response
    }
}

/// The rest of an answer that broke off: the error its read ended with, and then nothing.
struct Broken(Option<io::Error>);

impl Read for Broken {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        self.0.take().map_or(Ok(0), Err)
    }
}

/// The most bytes of a credentialed request's body that are kept to send it again after a `401`.
/// A git fetch's or push's first request (the advertisement) has none, so a credential the forge
/// refuses is met there; a larger body is answered with the refusal instead.
const MOST_RESENT: usize = 1 << 20;

/// Of a body too large to send again, the bytes kept to word its refusal: a push's commands come
/// before its pack.
const MOST_WORDED: usize = 64 << 10;

/// What is kept of a credentialed request's body for a `401`.
enum Kept {
    /// The whole of it: the request can be sent again.
    Whole(Vec<u8>),
    /// Its start only: the refusal is worded from it, and nothing is sent again.
    Start(Vec<u8>),
    /// Nothing: the request carried no credential.
    Nothing,
}

/// The chat's request as it was read: what the core decides again for a second send.
struct ChatRequest<'a> {
    head: &'a RequestHead,
    headers: &'a [(String, String)],
}

fn send(
    w: &Wiring,
    rh: &RequestHead,
    forwarded: &Forwarded,
    body: Vec<u8>,
) -> Result<UpstreamResponse, super::upstream::UpstreamError> {
    w.upstream.send(UpstreamRequest {
        method: rh.method.to_ascii_uppercase(),
        url: forwarded.upstream.clone(),
        headers: upstream_headers(&forwarded.headers),
        body,
    })
}

/// The forge did not answer `forwarded`. A carried merge may have been made all the same, so its
/// chat is told to read the request, never that the forge was not reached.
fn could_not_reach<W: Write>(
    w: &Wiring,
    out: &mut W,
    forwarded: &Forwarded,
    e: &super::upstream::UpstreamError,
) -> io::Result<()> {
    let said = match forwarded.no_answer_said() {
        Some(said) => {
            w.proxy
                .merge_answered(&w.chat, forwarded, &MergeEnding::NoAnswer);
            said
        }
        None => format!("purlis could not reach the forge: {e}"),
    };
    write_answer(out, 502, &message(&said))
}

/// Why a request the forge answered `401` was not sent again, and what its chat is told.
enum NotAgain {
    /// Refused, in the refusal's own words.
    Refused(Vec<u8>, Refusal),
    /// Refused, in these words, or in the refusal's own where there are none.
    Said(Vec<u8>, Refusal, Option<String>),
    /// Held for the person: what they were asked.
    Held(Vec<u8>, Refusal, String),
}

/// **The forge answered `401` to the person's credential** (#8025): the credential's source is
/// told, and renews it once where it can. Only then is the request decided afresh and sent **once
/// more**, and only with a credential that is not the one refused. A credential nothing will renew
/// is refused as with no sign-in ([`Refusal::NoCredential`]). A second `401`, a renewal that
/// cannot be made now, a credential that did not change, or a body too large to send again is
/// answered with [`Refusal::CredentialRenewing`]: what is renewing and when to try again. Never a
/// bare `401`, and never the request without a credential.
fn again<W: Write>(
    w: &Wiring,
    out: &mut W,
    chat: &ChatRequest<'_>,
    refused: &Forwarded,
    kept: Kept,
    side: &ChatSide<'_>,
) -> io::Result<()> {
    let rh = chat.head;
    // A merge that was not made: the forge refused the credential, not the merge.
    let unmerged = |sent: &Forwarded| {
        if sent.is_carried_merge() {
            w.proxy
                .merge_answered(&w.chat, sent, &MergeEnding::refused_with(401));
        }
    };
    let (mut next, chat_body) = match renewed(w, chat, refused, kept) {
        Ok(next) => next,
        Err(why) => {
            unmerged(refused);
            return not_again(w, out, chat, why);
        }
    };
    // The refused credential is still the person's: the second answer may not hold it either.
    next.also_never(refused);
    let body = next.body.take().unwrap_or_else(|| chat_body.clone());
    match send(w, rh, &next, body) {
        Ok(response) if response.status == 401 => {
            drop(response);
            unmerged(&next);
            refuse(w, out, chat, &chat_body, Refusal::CredentialRenewing)
        }
        Ok(response) => {
            let response = ended(w, &next, response);
            answer(w, out, rh, &next, response, side, false)
        }
        Err(e) => could_not_reach(w, out, &next, &e),
    }
}

/// The request to send again in place of `refused`, with the chat's own body, or why there is none.
fn renewed(
    w: &Wiring,
    chat: &ChatRequest<'_>,
    refused: &Forwarded,
    kept: Kept,
) -> Result<(Forwarded, Vec<u8>), NotAgain> {
    let renewed = w.proxy.credential_refused(&w.chat, refused);
    let (body, whole) = match kept {
        Kept::Whole(body) => (body, true),
        Kept::Start(body) => (body, false),
        Kept::Nothing => (Vec::new(), false),
    };
    match renewed {
        CredentialRefused::SignInAgain => {
            return Err(NotAgain::Refused(body, Refusal::NoCredential));
        }
        CredentialRefused::Renewed if whole => {}
        CredentialRefused::Renewed | CredentialRefused::RetryIn(_) => {
            return Err(NotAgain::Refused(body, Refusal::CredentialRenewing));
        }
    }
    let inbound = Inbound {
        head: chat.head,
        headers: chat.headers,
        body: &body,
    };
    let (outcome, none_said) = w.proxy.handle_again(&w.chat, &inbound, refused);
    match outcome {
        Outcome::Forward(next)
            if next.credentialed
                && next.class == refused.class
                && next.upstream == refused.upstream
                && !next.same_credential(refused) =>
        {
            Ok((next, body))
        }
        Outcome::Refused(Refusal::NoCredential) => {
            let said = w.proxy.no_sign_in_said(&w.chat, chat.headers, none_said);
            Err(NotAgain::Said(body, Refusal::NoCredential, said))
        }
        Outcome::Refused(refusal) => Err(NotAgain::Refused(body, refusal)),
        // As a first held act is answered: what the person was asked.
        Outcome::Held(held) => Err(NotAgain::Held(body, held.refusal, held.said)),
        _ => Err(NotAgain::Refused(body, Refusal::CredentialRenewing)),
    }
}

/// What the chat is told of a request that was not sent again.
fn not_again<W: Write>(
    w: &Wiring,
    out: &mut W,
    chat: &ChatRequest<'_>,
    why: NotAgain,
) -> io::Result<()> {
    let rh = chat.head;
    match why {
        NotAgain::Refused(body, refusal) => refuse(w, out, chat, &body, refusal),
        NotAgain::Said(body, refusal, said) => {
            if git_refused(out, &rh.method, &rh.target, &body, refusal, &said)? {
                return Ok(());
            }
            refused_saying(out, refusal, said)
        }
        NotAgain::Held(body, refusal, held) => {
            let said = Some(held.clone());
            if git_refused(out, &rh.method, &rh.target, &body, refusal, &said)? {
                return Ok(());
            }
            write_answer(out, 403, &message(&held))
        }
    }
}

/// `refusal`, answered as a first refusal is: in git's words to git, and with the refusal's own
/// sentence to anything else.
fn refuse<W: Write>(
    w: &Wiring,
    out: &mut W,
    chat: &ChatRequest<'_>,
    body: &[u8],
    refusal: Refusal,
) -> io::Result<()> {
    let rh = chat.head;
    let said = w.proxy.refused_said(&w.chat, rh, chat.headers, refusal);
    if git_refused(out, &rh.method, &rh.target, body, refusal, &said)? {
        return Ok(());
    }
    refused_saying(out, refusal, said)
}

/// What the chat is sent of the forge's answer.
fn answer<W: Write>(
    w: &Wiring,
    out: &mut W,
    rh: &RequestHead,
    forwarded: &Forwarded,
    mut response: UpstreamResponse,
    side: &ChatSide<'_>,
    followed: bool,
) -> io::Result<()> {
    let needles: Vec<Vec<u8>> = forwarded.leak_needles().map(<[u8]>::to_vec).collect();
    let content_type = header(&response.headers, "content-type").map(str::to_string);
    let mut scanner = Scanner::new(needles, is_text(content_type.as_deref()));
    for (_, value) in &response.headers {
        if scanner.holds(value.as_bytes()) {
            return write_answer(
                out,
                502,
                &message("purlis did not pass the forge's answer on"),
            );
        }
    }
    let base = Url::parse(&forwarded.upstream).ok();
    let status = response.status;

    // A redirect.
    if matches!(status, 301 | 302 | 303 | 307 | 308)
        && let (Some(location), Some(base)) = (header(&response.headers, "location"), &base)
    {
        return redirect(
            w, out, rh, forwarded, &response, location, base, side, followed,
        );
    }
    if let Some(encoding) = header(&response.headers, "content-encoding")
        && !encoding.eq_ignore_ascii_case("identity")
    {
        return write_answer(out, 502, &message("the forge's answer is encoded"));
    }

    let headers = chat_headers(&response.headers, base.as_ref(), side);
    let no_body = rh.method.eq_ignore_ascii_case("HEAD") || matches!(status, 204 | 304);
    if no_body {
        write_head(
            out,
            status,
            &with_length(headers, header(&response.headers, "content-length")),
        )?;
        return out.flush();
    }

    // What the core is told of what the forge said: a push's report and its advertisement.
    let buffered_limit = match forwarded.class {
        Class::GitPush => Some(1 << 20),
        Class::LfsBatch if status == 200 => Some(4 << 20),
        Class::GitRefs if forwarded.upstream.contains("service=git-receive-pack") => Some(64 << 20),
        _ => None,
    };
    if let Some(limit) = buffered_limit {
        let mut raw = Vec::new();
        let read = response
            .body
            .by_ref()
            .take(limit as u64 + 1)
            .read_to_end(&mut raw);
        if read.is_err() || raw.len() > limit {
            return write_answer(
                out,
                502,
                &message("the forge's answer is too large to read"),
            );
        }
        // An LFS batch's answer names storage on other hosts, with credentials of their own: the
        // chat is given addresses on the host it reached, and the rest stays here.
        let for_chat = if forwarded.class == Class::LfsBatch {
            match lfs::rewrite_batch(&raw, &rh.host, side.hosts, &w.storage) {
                Ok(rewritten) => rewritten,
                Err(sentence) => return write_answer(out, 502, &message(sentence)),
            }
        } else {
            raw.clone()
        };
        let Ok(mut safe) = scanner.feed(&for_chat) else {
            return write_answer(
                out,
                502,
                &message("purlis did not pass the forge's answer on"),
            );
        };
        let Ok(rest) = scanner.finish() else {
            return write_answer(
                out,
                502,
                &message("purlis did not pass the forge's answer on"),
            );
        };
        safe.extend(rest);
        if status == 200 {
            match forwarded.class {
                Class::GitPush if push_fully_accepted(&raw) => {
                    w.proxy.confirm_push(&w.chat, forwarded);
                }
                Class::GitRefs => {
                    w.proxy.note_advertised(
                        &w.chat,
                        &forwarded.host,
                        &forwarded.repo,
                        advertised_branches(&raw),
                    );
                }
                _ => {}
            }
        }
        write_head(
            out,
            status,
            &with_length(headers, Some(&safe.len().to_string())),
        )?;
        out.write_all(&safe)?;
        return out.flush();
    }

    // Everything else streams. The first read is scanned before anything is sent, so an answer
    // that holds the credential in its first bytes is refused whole.
    let known = header(&response.headers, "content-length").map(str::to_string);
    let redacts = is_text(content_type.as_deref());
    let mut buf = vec![0u8; 32 * 1024];
    let first = read_some(&mut response.body, &mut buf)?;
    let mut ready = match scanner.feed(&buf[..first]) {
        Ok(ready) => ready,
        Err(_) => {
            return write_answer(
                out,
                502,
                &message("purlis did not pass the forge's answer on"),
            );
        }
    };
    let by_length = known.as_deref().filter(|_| !redacts);
    let mut out_headers = headers;
    match by_length {
        Some(length) => out_headers.push(("Content-Length".to_string(), length.to_string())),
        None => out_headers.push(("Transfer-Encoding".to_string(), "chunked".to_string())),
    }
    write_head(out, status, &out_headers)?;
    let chunked = by_length.is_none();
    // From here the answer may run as long as it keeps moving: each piece must reach the chat
    // within the idle limit, which a slow reader of a long pack does, and one that takes a byte a
    // minute does not.
    within(w.limits.io_timeout);
    emit(out, &ready, chunked)?;
    if first == 0 {
        let rest = scanner.finish().map_err(|_| leak())?;
        emit(out, &rest, chunked)?;
    } else {
        loop {
            let n = read_some(&mut response.body, &mut buf)?;
            within(w.limits.io_timeout);
            if n == 0 {
                let rest = scanner.finish().map_err(|_| leak())?;
                emit(out, &rest, chunked)?;
                break;
            }
            ready = scanner.feed(&buf[..n]).map_err(|_| leak())?;
            emit(out, &ready, chunked)?;
        }
    }
    if chunked {
        finish_chunks(out)
    } else {
        out.flush()
    }
}

fn leak() -> io::Error {
    io::Error::other("the forge's answer held the credential: not sent")
}

fn read_some<R: Read + ?Sized>(from: &mut R, buf: &mut [u8]) -> io::Result<usize> {
    loop {
        match from.read(buf) {
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            other => return other,
        }
    }
}

fn emit<W: Write>(out: &mut W, bytes: &[u8], chunked: bool) -> io::Result<()> {
    if chunked {
        write_chunk(out, bytes)
    } else {
        out.write_all(bytes)
    }
}

fn with_length(mut headers: Vec<(String, String)>, length: Option<&str>) -> Vec<(String, String)> {
    if let Some(length) = length {
        headers.push(("Content-Length".to_string(), length.to_string()));
    }
    headers
}

/// The forge's headers as the chat is sent them.
fn chat_headers(
    sent: &[(String, String)],
    base: Option<&Url>,
    side: &ChatSide<'_>,
) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (name, value) in sent {
        if is_dropped_header(name) {
            continue;
        }
        match (normal(name).as_str(), base) {
            ("link", Some(base)) => {
                if let Some(link) = side.link(value, base) {
                    out.push((name.clone(), link));
                }
            }
            ("location" | "content-location", Some(base)) => {
                if let Some(address) = side.address(value, base) {
                    out.push((name.clone(), address));
                }
            }
            ("link" | "location" | "content-location", None) => {}
            _ => out.push((name.clone(), value.clone())),
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn redirect<W: Write>(
    w: &Wiring,
    out: &mut W,
    rh: &RequestHead,
    forwarded: &Forwarded,
    response: &UpstreamResponse,
    location: &str,
    base: &Url,
    side: &ChatSide<'_>,
    followed: bool,
) -> io::Result<()> {
    let refuse = |out: &mut W| {
        write_answer(
            out,
            502,
            &message("the forge redirected to a host purlis does not carry"),
        )
    };
    let Ok(target) = base.join(location.trim()) else {
        return refuse(out);
    };
    let host = target
        .host_str()
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let plain_https = target.scheme() == "https"
        && target.username().is_empty()
        && target.password().is_none()
        && target.port().is_none_or(|p| p == 443);
    let storage = plain_https && is_download_host(&host);

    // A run's logs and artifacts are served from CI storage (#7358): followed here like a
    // download host, but never handed to the chat to tunnel to.
    // Only for a credentialed read of the API: the address is signed for what the API answered.
    // GitHub's is followed for the chat on its unix socket only. GitLab's has no socket: `glab`
    // reaches the listener inside TLS, so it is followed there too: for gitlab.com, to the one
    // bucket GitLab names, and for any instance, to the one host the project's committed settings
    // name for that very instance, host and port (G9b-I, [`follows_gitlab_ci_storage`]).
    let ci_read = plain_https && forwarded.class == Class::ApiRead && forwarded.credentialed;
    let ci_storage = ci_read
        && match forwarded.kind {
            Some(Kind::GitHub) => side.socket && is_ci_storage_host(&host),
            Some(Kind::GitLab) => {
                let port = base.port_or_known_default().unwrap_or(443);
                let named = w.proxy.gitlab_ci_storage(&forwarded.host, port);
                follows_gitlab_ci_storage(&forwarded.host, named.as_deref(), &host, target.path())
            }
            None => false,
        };

    // `gh` on its socket cannot follow a redirect to a storage host: it is followed here, once,
    // anonymously, and what it answers is streamed. A second redirect is not followed.
    if ((storage && side.socket) || ci_storage)
        && rh.method.eq_ignore_ascii_case("GET")
        && !followed
    {
        let kept = ["accept", "range", "if-none-match", "if-modified-since"];
        let request = UpstreamRequest {
            method: "GET".to_string(),
            url: target.to_string(),
            headers: forwarded
                .headers
                .iter()
                .filter(|(n, _)| kept.contains(&normal(n).as_str()))
                .cloned()
                .collect(),
            body: Vec::new(),
        };
        // The credential is gone with the headers: nothing of the request but what is kept.
        let anonymous = Forwarded::anonymous_follow(forwarded, target.as_str());
        return match w.upstream.send(request) {
            Ok(next) => answer(w, out, rh, &anonymous, next, side, true),
            Err(e) => write_answer(
                out,
                502,
                &message(&format!("purlis could not reach the forge: {e}")),
            ),
        };
    }
    // Inside TLS the chat follows a redirect to a storage host itself (a tunnel, never terminated).
    let address = if storage && !side.socket {
        Some(target.to_string())
    } else {
        side.address(location, base)
    };
    let Some(address) = address else {
        return refuse(out);
    };
    let mut headers = chat_headers(&response.headers, Some(base), side);
    headers.retain(|(n, _)| normal(n) != "location");
    headers.push(("Location".to_string(), address));
    headers.push(("Content-Length".to_string(), "0".to_string()));
    write_head(out, response.status, &headers)?;
    out.flush()
}

/// Fetch the object behind a token the listener gave the chat, with the headers the forge gave
/// with it, and none of the person's. A token that was never given, has expired or was given on
/// another host is refused.
fn serve_storage<W: Write>(
    w: &Wiring,
    out: &mut W,
    asked: &RequestHead,
    token: &str,
    headers: &[(String, String)],
) -> io::Result<()> {
    let Some((url, mut sent)) = w.storage.lookup(token, &asked.host) else {
        w.proxy.note_refused(&w.chat, asked, Refusal::NotOnList);
        return refused(out, Refusal::NotOnList);
    };
    w.proxy.note_allowed(&w.chat, asked);
    let kept = ["accept", "range", "if-none-match", "if-modified-since"];
    sent.extend(
        headers
            .iter()
            .filter(|(n, _)| kept.contains(&normal(n).as_str()))
            .cloned(),
    );
    let forwarded = Forwarded::for_storage(&asked.host, &url);
    let hosts = w.proxy.terminable_hosts(&w.chat);
    let side = ChatSide {
        hosts: &hosts,
        socket: false,
        alias: None,
    };
    let request = UpstreamRequest {
        method: "GET".to_string(),
        url,
        headers: sent,
        body: Vec::new(),
    };
    match w.upstream.send(request) {
        Ok(response) => answer(w, out, asked, &forwarded, response, &side, true),
        Err(e) => write_answer(
            out,
            502,
            &message(&format!("purlis could not reach the storage: {e}")),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ZERO: &str = "0000000000000000000000000000000000000000";
    const TIP: &str = "1111111111111111111111111111111111111111";

    fn pkt(line: &str) -> Vec<u8> {
        format!("{:04x}{line}", line.len() + 4).into_bytes()
    }

    fn push_of(commands: &[&str]) -> Vec<u8> {
        let mut body = Vec::new();
        for command in commands {
            body.extend(pkt(command));
        }
        body.extend(b"0000PACK");
        body
    }

    fn read(commands: &[&str]) -> Option<PushRead> {
        let forwarded = Forwarded::for_storage("gitlab.com", "https://gitlab.com/x");
        read_push(&forwarded, 443, &push_of(commands))
    }

    #[test]
    fn a_push_is_read_with_the_host_port_and_pack_it_was_sent_to() {
        let said = format!("{ZERO} {TIP} refs/heads/work\0 report-status");

        let push = read(&[&said]).expect("a push");

        assert_eq!((push.host.as_str(), push.port), ("gitlab.com", 443));
        assert_eq!(push.updates.len(), 1);
        assert_eq!(push.updates[0].new, TIP);
        assert_eq!(push.pack, b"PACK");
    }

    #[test]
    fn an_update_of_a_branch_the_core_marked_reaches_the_gate_as_one_that_must_fast_forward() {
        let mut forwarded = Forwarded::for_storage("gitlab.com", "https://gitlab.com/x");
        forwarded.fast_forward_only = vec!["theirs".to_owned()];
        let theirs = format!("{TIP} {TIP} refs/heads/theirs\0 report-status");
        let mine = format!("{TIP} {TIP} refs/heads/mine");
        let tag = format!("{TIP} {TIP} refs/tags/theirs");

        let push = read_push(&forwarded, 443, &push_of(&[&theirs, &mine, &tag])).expect("a push");

        let marked: Vec<bool> = push.updates.iter().map(|u| u.fast_forward_only).collect();
        assert_eq!(marked, [true, false, false]);
    }

    #[test]
    fn an_id_that_is_not_forty_or_sixty_four_hex_digits_is_not_a_push_that_is_read() {
        for bad in [
            format!("{ZERO} abc123 refs/heads/work"),
            format!("{ZERO} {}zz refs/heads/work", &TIP[..38]),
            format!("short {TIP} refs/heads/work"),
            format!("{ZERO} {TIP}0 refs/heads/work"),
        ] {
            assert!(read(&[&bad]).is_none(), "{bad}");
        }
    }

    #[test]
    fn a_sha256_id_is_read() {
        let zero = "0".repeat(64);
        let tip = "a".repeat(64);

        let push = read(&[&format!("{zero} {tip} refs/heads/work")]).expect("a push");

        assert_eq!(push.updates[0].new, tip);
    }

    fn answered_with(target: &str, body: &[u8], why: &str) -> String {
        let mut out = Vec::new();
        gate_refused(&mut out, target, body, why).unwrap();
        String::from_utf8_lossy(&out).into_owned()
    }

    #[test]
    fn a_push_the_gate_refuses_is_a_report_status_naming_each_ref_and_the_reason() {
        let body = push_of(&[
            &format!("{ZERO} {TIP} refs/heads/one\0 report-status side-band-64k"),
            &format!("{ZERO} {TIP} refs/heads/two"),
        ]);
        let said = answered_with(
            "/o/r.git/git-receive-pack",
            &body,
            "purlis did not send this push: its base is not read yet; try again in a minute.",
        );
        assert!(said.starts_with("HTTP/1.1 200"), "{said}");
        assert!(
            said.contains("application/x-git-receive-pack-result"),
            "{said}"
        );
        for want in [
            "unpack ok",
            "ng refs/heads/one purlis did not send this push: its base is not read yet",
            "ng refs/heads/two purlis did not send this push: its base is not read yet",
        ] {
            assert!(said.contains(want), "{want}: {said}");
        }
    }

    #[test]
    fn a_push_whose_commands_do_not_read_is_refused_in_gits_unpack_status_with_the_reason() {
        // git prints `error: remote unpack failed: <reason>` and exits non-zero, where a `403`
        // read to it as "the remote end hung up unexpectedly" and "Everything up-to-date" (#7878).
        let said = answered_with("/o/r.git/git-receive-pack", b"0000PACK", "purlis: no");
        assert!(said.starts_with("HTTP/1.1 200"), "{said}");
        assert!(said.ends_with("0016unpack purlis: no\n0000"), "{said}");
    }

    #[test]
    fn gits_probe_is_known_from_a_push() {
        assert!(git::is_probe(b"0000"));
        for body in [&b"00000000"[..], b"0000PACK", b"", b"0004"] {
            assert!(!git::is_probe(body), "{body:?}");
        }
        assert!(!git::is_probe(&push_of(&[&format!(
            "{ZERO} {TIP} refs/heads/a"
        )])));
    }
}
