// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The fake forge over loopback HTTP** (#9501): what a scenario spec puts behind the real
//! window, where no test can hand the window a [`FakeForge`] in-process.
//!
//! A forge's address is spelled as a path: `http://127.0.0.1:<port>/<host>/<path>` is asked of
//! the fake as `https://<host>/<path>`, so one server answers `api.github.com`, `github.com`'s
//! git and `gitlab.com` alike, and the `e2e` build routes a push of `https://github.com/…` there.
//!
//! **The control surface**, under `/_fake/`, is what a spec does that no client of a forge does:
//!
//! - `POST /_fake/ci` `{"branch", "workflow", "queued_seconds"?, "jobs": [{"name",
//!   "conclusion", "seconds"}]}`: the CI plan a push to `branch` runs ([`crate::Ci::on_push`]);
//! - `POST /_fake/clock` `{"advance_seconds"}`: moves the fake's clock on;
//! - `GET /_fake/unknown`: every request the fake had no answer for, as a JSON list.
//!
//! An issue is opened, and a request merged, through the forge's own REST, as a person's client
//! would. Each connection carries one exchange and is closed after it.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::time::Duration;

use purlis_core::forge::proxy::listener::{Upstream, UpstreamRequest};

use crate::{Conclusion, FakeForge, Job, Plan};

/// The prefix of the control surface's paths.
pub const CONTROL: &str = "/_fake/";

/// Answers every connection `listener` takes, each on a thread of its own, for as long as the
/// listener lives.
pub fn serve(fake: &Arc<FakeForge>, listener: &TcpListener) {
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let fake = Arc::clone(fake);
        let _ = std::thread::Builder::new()
            .name("fake-forge-exchange".into())
            .spawn(move || {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(120)));
                let Ok(writer) = stream.try_clone() else {
                    return;
                };
                exchange(&fake, &mut BufReader::new(stream), writer);
            });
    }
}

/// **One exchange**: the request on `reader` answered on `writer`, which is then done with.
/// A request that does not parse is answered `400`.
pub fn exchange(fake: &FakeForge, reader: &mut impl BufRead, writer: impl Write) {
    let request = read(reader);
    written(request.map(|request| answer(fake, request)), writer);
}

/// **[`exchange`], for a client that was sent here in the forge's own place**: the forge is the one
/// the request's `Host` names, as a machine whose `github.com` is this fake asks it. No control
/// surface is served.
pub fn exchange_as_the_host(fake: &FakeForge, reader: &mut impl BufRead, writer: impl Write) {
    let answer = read(reader).map(|request| {
        let host = request.header("host").unwrap_or_default();
        match forge_url(&format!("/{host}{}", request.target)) {
            Some(url) => sent(fake, request, url),
            None => Answer::text(404, "the request names no host of a forge"),
        }
    });
    written(answer, writer);
}

fn written(answer: Option<Answer>, mut writer: impl Write) {
    answer
        .unwrap_or_else(|| Answer::text(400, "the fake forge could not read the request"))
        .write(&mut writer);
    let _ = writer.flush();
}

/// A request as it came: its method, its path and query, its headers and its body, read whole.
struct Request {
    method: String,
    target: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

struct Answer {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Answer {
    fn text(status: u16, text: &str) -> Answer {
        Answer {
            status,
            headers: vec![("Content-Type".into(), "text/plain".into())],
            body: text.as_bytes().to_vec(),
        }
    }

    fn json(value: &serde_json::Value) -> Answer {
        Answer {
            status: 200,
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: value.to_string().into_bytes(),
        }
    }

    fn write(&self, to: &mut impl Write) {
        let mut head = format!("HTTP/1.1 {} {}\r\n", self.status, reason(self.status));
        for (name, value) in &self.headers {
            if name.eq_ignore_ascii_case("content-length")
                || name.eq_ignore_ascii_case("connection")
                || name.eq_ignore_ascii_case("transfer-encoding")
            {
                continue;
            }
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        head.push_str(&format!(
            "Content-Length: {}\r\nConnection: close\r\n\r\n",
            self.body.len()
        ));
        let _ = to.write_all(head.as_bytes());
        let _ = to.write_all(&self.body);
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        304 => "Not Modified",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        422 => "Unprocessable Entity",
        500 => "Internal Server Error",
        _ => "Answer",
    }
}

/// The next request on `reader`: its head parsed by `httparse`, its body read by its length or
/// put back together where it was chunked, and ungzipped where git gzipped it.
fn read(reader: &mut impl BufRead) -> Option<Request> {
    let mut head = Vec::new();
    loop {
        let before = head.len();
        if reader.read_until(b'\n', &mut head).ok()? == 0 {
            return None;
        }
        if head[before..] == *b"\r\n" || head[before..] == *b"\n" {
            break;
        }
    }
    let mut slots = [httparse::EMPTY_HEADER; 64];
    let mut parsed = httparse::Request::new(&mut slots);
    if !parsed.parse(&head).ok()?.is_complete() {
        return None;
    }
    let mut request = Request {
        method: parsed.method?.to_owned(),
        target: parsed.path?.to_owned(),
        headers: parsed
            .headers
            .iter()
            .map(|h| {
                (
                    h.name.to_owned(),
                    String::from_utf8_lossy(h.value).trim().to_owned(),
                )
            })
            .collect(),
        body: Vec::new(),
    };
    let body = if request
        .header("transfer-encoding")
        .is_some_and(|v| v.to_ascii_lowercase().contains("chunked"))
    {
        unchunked(reader)?
    } else {
        let length: usize = request
            .header("content-length")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        let mut body = vec![0; length];
        reader.read_exact(&mut body).ok()?;
        body
    };
    request.body = if request
        .header("content-encoding")
        .is_some_and(|v| v.eq_ignore_ascii_case("gzip"))
    {
        let mut plain = Vec::new();
        flate2::read::GzDecoder::new(&body[..])
            .read_to_end(&mut plain)
            .ok()?;
        request
            .headers
            .retain(|(n, _)| !n.eq_ignore_ascii_case("content-encoding"));
        plain
    } else {
        body
    };
    Some(request)
}

fn unchunked(reader: &mut impl BufRead) -> Option<Vec<u8>> {
    let mut body = Vec::new();
    loop {
        let mut size = String::new();
        reader.read_line(&mut size).ok()?;
        let size = usize::from_str_radix(size.trim().split(';').next()?, 16).ok()?;
        if size == 0 {
            let mut end = String::new();
            let _ = reader.read_line(&mut end);
            return Some(body);
        }
        let mut chunk = vec![0; size + 2];
        reader.read_exact(&mut chunk).ok()?;
        body.extend_from_slice(&chunk[..size]);
    }
}

/// The headers a client sends for the connection alone, which the fake is never handed.
const HOP: &[&str] = &[
    "host",
    "connection",
    "content-length",
    "transfer-encoding",
    "keep-alive",
];

fn answer(fake: &FakeForge, request: Request) -> Answer {
    if let Some(control) = request.target.strip_prefix(CONTROL) {
        return controlled(fake, &request.method, control, &request.body);
    }
    let Some(url) = forge_url(&request.target) else {
        return Answer::text(
            404,
            "the fake forge is asked at /<host>/<path>, such as /api.github.com/user",
        );
    };
    sent(fake, request, url)
}

/// What the fake answers `request` as one for `url`.
fn sent(fake: &FakeForge, request: Request, url: String) -> Answer {
    let headers = request
        .headers
        .into_iter()
        .filter(|(name, _)| !HOP.iter().any(|hop| name.eq_ignore_ascii_case(hop)))
        .collect();
    match fake.send(UpstreamRequest {
        method: request.method,
        url,
        headers,
        body: request.body,
    }) {
        Ok(mut reply) => {
            let mut body = Vec::new();
            let _ = reply.body.read_to_end(&mut body);
            Answer {
                status: reply.status,
                headers: reply.headers,
                body,
            }
        }
        Err(why) => Answer::text(500, &why.0),
    }
}

/// **The forge address a served path names**: `/<host>/<path>` is `https://<host>/<path>`, its
/// query kept. `None` for a path with no host in it.
#[must_use]
pub fn forge_url(target: &str) -> Option<String> {
    let rest = target.strip_prefix('/')?;
    let host = rest.split(['/', '?']).next()?;
    if host.is_empty() || !host.contains('.') {
        return None;
    }
    let after = &rest[host.len()..];
    let after = if after.is_empty() { "/" } else { after };
    Some(format!("https://{host}{after}"))
}

/// A CI job as the control surface takes it.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct JobAsked {
    name: String,
    conclusion: String,
    #[serde(default)]
    seconds: u64,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct PlanAsked {
    branch: String,
    workflow: String,
    /// How long the run waits in the queue: ten seconds, as [`Plan::new`] has it, unless said.
    #[serde(default)]
    queued_seconds: Option<u64>,
    jobs: Vec<JobAsked>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ClockAsked {
    advance_seconds: u64,
}

fn conclusion(word: &str) -> Option<Conclusion> {
    Some(match word {
        "success" => Conclusion::Success,
        "failure" => Conclusion::Failure,
        "cancelled" => Conclusion::Cancelled,
        "timed_out" => Conclusion::TimedOut,
        "skipped" => Conclusion::Skipped,
        "neutral" => Conclusion::Neutral,
        _ => return None,
    })
}

fn controlled(fake: &FakeForge, method: &str, path: &str, body: &[u8]) -> Answer {
    match (method, path) {
        ("POST", "ci") => {
            let asked: PlanAsked = match serde_json::from_slice(body) {
                Ok(asked) => asked,
                Err(why) => return Answer::text(400, &format!("a CI plan: {why}")),
            };
            let mut plan = Plan::new(&asked.workflow);
            if let Some(queued) = asked.queued_seconds {
                plan = plan.queued_for(Duration::from_secs(queued));
            }
            for job in asked.jobs {
                let Some(ends) = conclusion(&job.conclusion) else {
                    return Answer::text(
                        400,
                        &format!("a job's conclusion: no {}", job.conclusion),
                    );
                };
                plan = plan.job(Job::new(&job.name, ends).takes(Duration::from_secs(job.seconds)));
            }
            fake.ci().on_push(&asked.branch, plan);
            Answer::json(&serde_json::json!({}))
        }
        ("POST", "clock") => {
            let asked: ClockAsked = match serde_json::from_slice(body) {
                Ok(asked) => asked,
                Err(why) => return Answer::text(400, &format!("a clock move: {why}")),
            };
            fake.clock()
                .advance(Duration::from_secs(asked.advance_seconds));
            Answer::json(&serde_json::json!({}))
        }
        ("GET", "unknown") => Answer::json(&serde_json::json!(fake.unknown())),
        _ => Answer::text(
            404,
            &format!("the fake forge's control has no {method} {path}"),
        ),
    }
}

#[cfg(test)]
mod tests;
