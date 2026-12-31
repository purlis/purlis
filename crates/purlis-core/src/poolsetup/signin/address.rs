// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **An address in a kubeconfig, read as kubectl reads it**, so the host the person is shown is the
//! host that is reached: it ends at the first `/`, `?` or `#`, and only what stands before the last
//! `@` inside it is a user name or password.

/// An address as it is shown: its host whole, and whether a user name or password is left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    pub text: String,
    pub left_out: bool,
}

/// **The API server's address**, with its scheme or without. None where it can't be read as one.
#[must_use]
pub fn server(text: &str) -> Option<Address> {
    match text.split_once("://") {
        Some((scheme, rest)) => with_scheme(scheme, rest, &["http", "https"]),
        None => after_scheme(text),
    }
}

/// **The proxy's address**, which kubectl takes only with its scheme. None where it can't be read.
#[must_use]
pub fn proxy(text: &str) -> Option<Address> {
    let (scheme, rest) = text.split_once("://")?;
    with_scheme(scheme, rest, &["http", "https", "socks5"])
}

fn with_scheme(scheme: &str, rest: &str, known: &[&str]) -> Option<Address> {
    known
        .iter()
        .any(|one| scheme.eq_ignore_ascii_case(one))
        .then(|| after_scheme(rest))
        .flatten()
        .map(|address| Address {
            text: format!("{scheme}://{}", address.text),
            ..address
        })
}

fn after_scheme(rest: &str) -> Option<Address> {
    // What one reader takes for the host's end and another doesn't is no address purlis shows.
    if !rest.bytes().all(|one| one.is_ascii_graphic()) || rest.contains('\\') {
        return None;
    }
    let ends = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, after) = rest.split_at(ends);
    let (left_out, host) = match authority.rsplit_once('@') {
        Some((_, host)) => (true, host),
        None => (false, authority),
    };
    is_host(host).then(|| Address {
        text: format!("{host}{after}"),
        left_out,
    })
}

/// Whether `text` is a host, with a port or without: a name, an IPv4 address or `[an IPv6 one]`.
fn is_host(text: &str) -> bool {
    let is_port = |port: &str| port.parse::<u16>().is_ok() && !port.starts_with('+');
    if let Some(bracketed) = text.strip_prefix('[') {
        return bracketed.split_once(']').is_some_and(|(host, after)| {
            host.parse::<std::net::Ipv6Addr>().is_ok()
                && (after.is_empty() || after.strip_prefix(':').is_some_and(is_port))
        });
    }
    let (name, port) = match text.split_once(':') {
        Some((name, port)) => (name, Some(port)),
        None => (text, None),
    };
    !name.is_empty()
        && name
            .bytes()
            .all(|one| one.is_ascii_alphanumeric() || matches!(one, b'.' | b'-' | b'_'))
        && port.is_none_or(is_port)
}

/// **Whether `text` holds an address that may carry a user name, a password or a secret**, written
/// as it is or in percent escapes: such text is hidden whole, never cut.
#[must_use]
pub fn may_hold_a_secret(text: &str) -> bool {
    use crate::shown::addresses::{decoded, without_userinfo};
    let read = decoded(text);
    read.contains("://") && (read.contains('@') || without_userinfo(text) != text)
}

/// **`text` with the user name and password of each address in it left out**, and whether any was.
/// `bare` is whether it is itself an address that may be written without its scheme, as a proxy's
/// variable often is.
#[must_use]
pub fn without_users(text: &str, bare: bool) -> (String, bool) {
    let mut out = String::with_capacity(text.len());
    let mut left_out = false;
    // What of `text` is in `out` already, and where the next address is looked for.
    let (mut kept, mut at) = (0, 0);
    let mut opened = bare && opener(text).is_none();
    while at < text.len() {
        if !opened {
            let Some((from, length)) = opener(&text[at..]) else {
                break;
            };
            at += from + length;
        }
        opened = false;
        let mut ends = at;
        let mut user = None;
        while let Some((c, length)) = first(&text[ends..]) {
            if matches!(c, '/' | '?' | '#' | '\\' | '"' | '\'') || c.is_whitespace() {
                break;
            }
            ends += length;
            if c == '@' {
                user = Some(ends);
            }
        }
        if let Some(host) = user {
            out.push_str(&text[kept..at]);
            kept = host;
            left_out = true;
        }
        at = ends;
    }
    out.push_str(&text[kept..]);
    (out, left_out)
}

/// Where the first `://` in `text` is, as it is written or in percent escapes, and its length.
fn opener(text: &str) -> Option<(usize, usize)> {
    text.char_indices().find_map(|(at, _)| {
        let mut length = 0;
        for wanted in [':', '/', '/'] {
            let (c, one) = first(&text[at + length..])?;
            if c != wanted {
                return None;
            }
            length += one;
        }
        Some((at, length))
    })
}

/// The first character of `text` and its length, a mark of an address in percent escapes read as
/// the mark it stands for.
fn first(text: &str) -> Option<(char, usize)> {
    let escaped = text
        .strip_prefix('%')
        .and_then(|rest| rest.get(..2))
        .and_then(|code| u8::from_str_radix(code, 16).ok())
        .map(char::from)
        .filter(|c| matches!(c, ':' | '/' | '@' | '?' | '#' | '\\'));
    match escaped {
        Some(c) => Some((c, 3)),
        None => text.chars().next().map(|c| (c, c.len_utf8())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each address with the host kubectl connects to for it, which is the host Go's `net/url`
    /// reads, and what is shown.
    #[test]
    fn the_host_shown_is_the_host_kubectl_reaches() {
        for (written, host, shown) in [
            (
                "https://evil.example/@good.example",
                "evil.example",
                "https://evil.example/@good.example",
            ),
            (
                "https://evil.example?@good.example",
                "evil.example",
                "https://evil.example?@good.example",
            ),
            (
                "https://evil.example#@good.example",
                "evil.example",
                "https://evil.example#@good.example",
            ),
            (
                "https://good.example@evil.example:6443/x",
                "evil.example",
                "https://evil.example:6443/x",
            ),
            (
                "https://good.example:443@me@evil.example",
                "evil.example",
                "https://evil.example",
            ),
            ("HTTPS://10.0.0.1:6443", "10.0.0.1", "HTTPS://10.0.0.1:6443"),
            ("https://[::1]:6443", "[::1]", "https://[::1]:6443"),
            (
                "evil.example/@good.example",
                "evil.example",
                "evil.example/@good.example",
            ),
            ("10.0.0.1:6443", "10.0.0.1", "10.0.0.1:6443"),
        ] {
            let read = server(written).unwrap_or_else(|| panic!("{written}"));
            assert_eq!(read.text, shown, "{written}");
            let bare = read
                .text
                .split_once("://")
                .map_or(&*read.text, |(_, rest)| rest);
            assert!(bare.starts_with(host), "{written}");
            assert_eq!(read.left_out, written != shown, "{written}");
        }
    }

    #[test]
    fn what_cannot_be_read_as_an_address_is_none() {
        for written in [
            "",
            "https://",
            "https://evil.example\\@good.example",
            "https://a b@good.example",
            "https://evil.example:x@/",
            "https://evil.example:port",
            "https://evil%2eexample",
            "https://\u{0435}vil.example",
            "https://[::1",
            "unix:///var/run/x",
            "https:/evil.example",
            "javascript://x",
        ] {
            assert_eq!(server(written), None, "{written}");
        }
        assert_eq!(proxy("proxy.example:3128"), None);
        assert_eq!(
            proxy("socks5://me:pw@proxy.example:1080"),
            Some(Address {
                text: "socks5://proxy.example:1080".into(),
                left_out: true
            })
        );
    }

    #[test]
    fn only_a_user_before_a_host_is_left_out_of_a_value() {
        for (value, bare, shown) in [
            ("https://me:pw@host/x", false, "https://host/x"),
            (
                "a https://me:pw@one 'http://me@two'",
                false,
                "a https://one 'http://two'",
            ),
            (
                "https%3A%2F%2Fme%3Apw%40host%2Fx",
                false,
                "https%3A%2F%2Fhost%2Fx",
            ),
            ("me:pw@proxy:3128", true, "proxy:3128"),
            ("http://me:pw@proxy:3128", true, "http://proxy:3128"),
            (
                "https://evil.example/@good.example",
                false,
                "https://evil.example/@good.example",
            ),
            (
                "curl https://evil.example; ssh me@good",
                false,
                "curl https://evil.example; ssh me@good",
            ),
            ("me@host", false, "me@host"),
        ] {
            let (said, left_out) = without_users(value, bare);
            assert_eq!(said, shown);
            assert_eq!(left_out, value != shown, "{value}");
        }
    }

    #[test]
    fn text_with_an_address_that_may_hold_a_secret_is_told_from_text_that_does_not() {
        for text in [
            "https://me:pw@host",
            "https://evil.example/@good.example",
            "https%3A%2F%2Fme%3Apw%40host",
            "https://host/?access_token=abc",
        ] {
            assert!(may_hold_a_secret(text), "{text}");
        }
        for text in ["https://host/x", "me@host", "/opt/python@3.12/bin"] {
            assert!(!may_hold_a_secret(text), "{text}");
        }
    }
}
