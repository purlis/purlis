// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! One HTTP/1.1 exchange: a request read whole, and an answer written whole with the connection
//! closed after it. `git http-backend` behind it is a CGI program, run once per request.

use std::io::{BufRead, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};

/// A request, its body read whole and put back together if it was chunked.
pub(crate) struct Request {
    pub(crate) method: String,
    /// The path and query, as asked.
    pub(crate) target: String,
    headers: Vec<(String, String)>,
    pub(crate) body: Vec<u8>,
}

impl Request {
    /// The value of the header `name`, any case.
    pub(crate) fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// The body as git meant it, ungzipped where it was sent gzipped; `None` where it says it
    /// is gzipped and is not.
    pub(crate) fn plain_body(&self) -> Option<Vec<u8>> {
        let Some(encoding) = self.header("content-encoding") else {
            return Some(self.body.clone());
        };
        if !encoding.eq_ignore_ascii_case("gzip") {
            return None;
        }
        let mut plain = Vec::new();
        flate2::read::GzDecoder::new(&self.body[..])
            .read_to_end(&mut plain)
            .ok()?;
        Some(plain)
    }
}

/// The next request on `reader`, or `None` where the client sent none or a head that does not
/// parse.
pub(crate) fn read(reader: &mut impl BufRead) -> Option<Request> {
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
        method: parsed.method?.to_string(),
        target: parsed.path?.to_string(),
        headers: parsed
            .headers
            .iter()
            .map(|h| {
                (
                    h.name.to_string(),
                    String::from_utf8_lossy(h.value).trim().to_string(),
                )
            })
            .collect(),
        body: Vec::new(),
    };
    request.body = if request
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
    Some(request)
}

/// A chunked body, put back together.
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

/// An answer: a status line's code and reason, its headers, its body.
pub(crate) struct Answer {
    pub(crate) status: String,
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) body: Vec<u8>,
}

impl Answer {
    /// An answer with no body.
    pub(crate) fn empty(status: &str, headers: &[(&str, &str)]) -> Answer {
        Answer {
            status: status.to_string(),
            headers: headers
                .iter()
                .map(|(n, v)| ((*n).to_string(), (*v).to_string()))
                .collect(),
            body: Vec::new(),
        }
    }

    /// Writes the answer whole, then says the connection is closed.
    pub(crate) fn write(&self, to: &mut impl Write) {
        let mut head = format!("HTTP/1.1 {}\r\n", self.status);
        for (name, value) in &self.headers {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        head.push_str(&format!(
            "Content-Length: {}\r\nConnection: close\r\n\r\n",
            self.body.len()
        ));
        let _ = to.write_all(head.as_bytes());
        let _ = to.write_all(&self.body);
        let _ = to.flush();
    }
}

/// `git http-backend`'s answer to `request` for `path` under `root`, its upload-pack serving
/// any oid the store holds (the forge's own rules have already said which it serves) and
/// reading objects from `alternates` too.
pub(crate) fn backend(
    root: &Path,
    request: &Request,
    path: &str,
    query: &str,
    alternates: &str,
) -> Answer {
    let mut backend = Command::new("git");
    backend
        .arg("http-backend")
        .env_clear()
        .env("PATH", crate::git::path())
        .env("HOME", root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_COUNT", "1")
        .env("GIT_CONFIG_KEY_0", "uploadpack.allowAnySHA1InWant")
        .env("GIT_CONFIG_VALUE_0", "true")
        .env("GIT_PROJECT_ROOT", root)
        .env("GIT_HTTP_EXPORT_ALL", "1")
        .env("REQUEST_METHOD", &request.method)
        .env("PATH_INFO", path)
        .env("QUERY_STRING", query)
        .env("CONTENT_LENGTH", request.body.len().to_string())
        .env("REMOTE_ADDR", "127.0.0.1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if !alternates.is_empty() {
        backend.env("GIT_ALTERNATE_OBJECT_DIRECTORIES", alternates);
    }
    for (header, variable) in [
        ("content-type", "CONTENT_TYPE"),
        ("content-encoding", "HTTP_CONTENT_ENCODING"),
        ("git-protocol", "HTTP_GIT_PROTOCOL"),
    ] {
        if let Some(value) = request.header(header) {
            backend.env(variable, value);
        }
    }
    let Ok(mut child) = purlis_core::forklock::spawn(&mut backend) else {
        return Answer::empty("500 Internal Server Error", &[]);
    };
    let mut input = child.stdin.take().expect("a piped stdin");
    let body = request.body.clone();
    let feeding = std::thread::spawn(move || {
        let _ = input.write_all(&body);
    });
    let Ok(out) = child.wait_with_output() else {
        return Answer::empty("500 Internal Server Error", &[]);
    };
    let _ = feeding.join();
    from_cgi(&out.stdout)
}

/// A CGI program's output as an answer: its `Status` header the status, its other headers kept.
fn from_cgi(cgi: &[u8]) -> Answer {
    let split = cgi
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|at| (at, 4))
        .or_else(|| cgi.windows(2).position(|w| w == b"\n\n").map(|at| (at, 2)));
    let (head, rest) = match split {
        Some((at, gap)) => (
            String::from_utf8_lossy(&cgi[..at]).into_owned(),
            &cgi[at + gap..],
        ),
        None => (String::new(), cgi),
    };
    let mut answer = Answer {
        status: "200 OK".to_string(),
        headers: Vec::new(),
        body: rest.to_vec(),
    };
    for line in head.lines() {
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("status") {
                answer.status = value.trim().to_string();
            } else {
                answer
                    .headers
                    .push((name.trim().to_string(), value.trim().to_string()));
            }
        }
    }
    answer
}
