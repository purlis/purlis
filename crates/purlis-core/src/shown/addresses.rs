// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **An address's user, password and secrets, taken out of words from elsewhere**: the one rule
//! for what a window shows of what Docker, ssh or a runner said, whether the address is written
//! in percent escapes, parted by a blank, or without a scheme.

/// `text` with the user and password before a host written `…`, word by word: in
/// `scheme://user[:password]@host`, the whole of what stands between `://` and the word's last
/// `@` (a password may hold a `/`), and in `user@host` without a scheme (as ssh writes it), what
/// stands before the `@`, a password holding any character. An image's digest at its full length
/// (`name[:tag]@sha256:…`) is no host ([`is_digest`]): it is kept, and what stands before it is
/// read as any other address.
///
/// A word written in percent escapes (`%3A`, `%2F`, `%40`) is read as it would be written
/// unescaped, and shown so where that hides a user. An address a blank parts
/// (`scheme://user:pass word@host`) loses what stands between its `://` and its `@` across the
/// words ([`parted_addresses`]).
pub fn without_userinfo(text: &str) -> String {
    // Words alone: two blanks in a row (a `\r\n`) part two words as one blank does.
    let mut words: Vec<String> = text
        .split(' ')
        .filter(|word| !word.is_empty())
        // Parameters first: an `@` inside one's value would otherwise be read as a user's.
        .map(|word| one_word(&without_secret_parameters(word)))
        .collect();
    parted_addresses(&mut words);
    words.join(" ")
}

/// How an escape of the character written `code` in hex stands at the start of `text`: how many
/// times it is escaped and how long it is. `%3F` is (1, 3); `%253F`, the same escaped again, is
/// (2, 5).
fn escape_at(text: &str, code: &str) -> Option<(usize, usize)> {
    let mut rest = text.strip_prefix('%')?;
    let mut depth = 1;
    loop {
        if rest.get(..2)?.eq_ignore_ascii_case(code) {
            return Some((depth, 1 + 2 * depth));
        }
        rest = rest.strip_prefix("25")?;
        depth += 1;
    }
}

/// What parts one parameter of an address from the next: the start of a query or a fragment, or
/// a mark between parameters.
struct Separator {
    /// How many times it is escaped: none where it is written as itself.
    depth: usize,
    length: usize,
    /// It starts a query.
    query: bool,
}

/// The separator `text` starts with, as written or as an escape, if it starts with one.
fn separator_at(text: &str) -> Option<Separator> {
    if let Some(ch @ ('?' | '&' | '#' | ';')) = text.chars().next() {
        return Some(Separator {
            depth: 0,
            length: 1,
            query: ch == '?',
        });
    }
    ["3f", "26", "23"].into_iter().find_map(|code| {
        escape_at(text, code).map(|(depth, length)| Separator {
            depth,
            length,
            query: code == "3f",
        })
    })
}

/// Whether a parameter called `name` carries a secret. Read without its case, its escapes or
/// the marks between its parts, so `access_token`, `accessToken` and `X-Amz-Security-Token` are
/// one kind of name.
fn is_secret_parameter(name: &str) -> bool {
    let mut read = name.to_owned();
    // A name inside an address inside an address is escaped more than once.
    loop {
        let once = percent_encoding::percent_decode_str(&read)
            .decode_utf8_lossy()
            .into_owned();
        if once == read {
            break;
        }
        read = once;
    }
    let compact: String = read
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|ch| ch.to_ascii_lowercase())
        .collect();
    // Whole names only, where the word ends many a harmless one (`monkey`, `bypass`).
    ["key", "pwd", "pass", "sig", "auth"].contains(&compact.as_str())
        || [
            "token",
            "secret",
            "password",
            "passwd",
            "passphrase",
            "credential",
            "credentials",
            "signature",
            "authorization",
            "apikey",
            "accesskey",
            "accesskeyid",
            "privatekey",
            "secretkey",
            "authkey",
            "sessionid",
            "jwt",
        ]
        .iter()
        .any(|end| compact.ends_with(end))
}

/// `word` with the value of each parameter that carries a secret written `…`: one whose name
/// says so ([`is_secret_parameter`]), or whose value has a credential's shape. Every other
/// parameter, and the rest of the address, stays as it is.
///
/// A value ends at the next `&` or `#`, or at a quote that closes the address; one introduced by
/// an escape (`%3F`, `%26`), an address inside an address, ends too at a separator escaped no
/// more times than that one. It does not end at a `;`, which a secret may hold: after `;name=`
/// the rest of the word is hidden, up to one of the marks above.
///
/// A secret value that holds an `@` cannot be told from a password that holds a `?`, so there
/// everything from the address's `://` on is written `…`.
fn without_secret_parameters(word: &str) -> String {
    let mut out = String::with_capacity(word.len());
    // What of `word` is already in `out`, and where the next separator is looked for.
    let mut kept = 0;
    let mut at = 0;
    while at < word.len() {
        let Some(mark) = separator_at(&word[at..]) else {
            at += word[at..].chars().next().map_or(1, char::len_utf8);
            continue;
        };
        let name_from = at + mark.length;
        at = name_from;
        let rest = &word[name_from..];
        let Some((name_ends, equals)) = rest.char_indices().find_map(|(index, ch)| {
            if ch == '=' {
                return Some((index, 1));
            }
            rest.get(index..)
                .and_then(|from| escape_at(from, "3d"))
                .map(|(_, length)| (index, length))
        }) else {
            continue;
        };
        let name = &rest[..name_ends];
        // A name with a separator in it is no name: the next pass reads from that separator.
        if (0..name.len()).any(|index| name.get(index..).and_then(separator_at).is_some()) {
            continue;
        }
        let from = name_from + name_ends + equals;
        let value = &word[from..];
        let length = value
            .char_indices()
            .find(|(index, ch)| {
                matches!(ch, '&' | '#' | '"' | '\'')
                    || value
                        .get(*index..)
                        .and_then(separator_at)
                        .is_some_and(|next| {
                            next.depth > 0 && next.depth <= mark.depth && !next.query
                        })
            })
            .map_or(value.len(), |(index, _)| index);
        let value = &value[..length];
        if value.is_empty()
            || !(is_secret_parameter(name) || crate::secretshape::secret_kind(value).is_some())
        {
            continue;
        }
        if decoded(value).contains('@')
            && let Some(scheme) = word.find("://")
        {
            return format!("{}…", &word[..scheme + 3]);
        }
        out.push_str(&word[kept..from]);
        out.push('…');
        kept = from + length;
        at = kept;
    }
    out.push_str(&word[kept..]);
    out
}

/// [`without_userinfo`] of one word, as it is written or as its percent escapes read.
fn one_word(word: &str) -> String {
    let hidden = without_userinfo_in(word);
    if hidden != word {
        return hidden;
    }
    match unescaped(word) {
        Some(read) => {
            let hidden = without_userinfo_in(&read);
            if hidden == read {
                word.to_owned()
            } else {
                hidden
            }
        }
        None => hidden,
    }
}

/// `word` with its escapes of `:`, `/` and `@` (`%3A`, `%2F`, `%40`, in either case) read as
/// those characters, where it holds an escaped `@`; `None` where it holds none.
fn unescaped(word: &str) -> Option<String> {
    word.to_ascii_lowercase()
        .contains("%40")
        .then(|| decoded(word))
}

/// `word` with its escapes of `:`, `/` and `@` (`%3A`, `%2F`, `%40`, in either case) read as
/// those characters, and every other character as it is.
pub fn decoded(word: &str) -> String {
    let mut read = String::with_capacity(word.len());
    let mut rest = word;
    while let Some(at) = rest.find('%') {
        read.push_str(&rest[..at]);
        let escaped = rest.get(at + 1..at + 3).map(str::to_ascii_lowercase);
        let ch = match escaped.as_deref() {
            Some("3a") => Some(':'),
            Some("2f") => Some('/'),
            Some("40") => Some('@'),
            _ => None,
        };
        match ch {
            Some(ch) => {
                read.push(ch);
                rest = &rest[at + 3..];
            }
            None => {
                read.push('%');
                rest = &rest[at + 1..];
            }
        }
    }
    read.push_str(rest);
    read
}

/// **An address a blank parts, hidden across its words**: a word `scheme://…:…` with no `@`,
/// then the first later word with one (before any word that is an address of its own), each read
/// as its percent escapes read ([`decoded`]). What stands between the `://` and that `@` is a
/// user's where the first word is not a host and a port (`scheme://host:port`), where the word
/// with the `@` comes right after it, or where that word is itself hidden as a user's
/// (`…@host`) or begins with its `@`: the words between go, and both are written `scheme://…` and `…@host`. A word
/// `scheme://user:…` that no `@` follows is written `scheme://…`.
///
/// **An address that has ended is left whole**, whatever follows it: a host, a port and a path whose
/// word ends as a report ends an address before its reason, `https://host:443/: denied` or
/// `"https://host:443/v2/": denied`.
fn parted_addresses(words: &mut Vec<String>) {
    let mut at = 0;
    while at < words.len() {
        let read = decoded(&words[at]);
        let Some(scheme) = read.find("://") else {
            at += 1;
            continue;
        };
        let rest = &read[scheme + 3..];
        let authority = rest.split('/').next().unwrap_or_default();
        if read.contains('@') || !authority.contains(':') {
            at += 1;
            continue;
        }
        let hosted = is_host_and_port(authority);
        let ended = rest.len() > authority.len() && (rest.ends_with("/:") || rest.ends_with("\":"));
        if hosted && ended {
            at += 1;
            continue;
        }
        let opened = read[..scheme + 3].to_owned();
        let next = words[at + 1..]
            .iter()
            .map(|later| decoded(later))
            .position(|later| later.contains('@') || later.contains("://"))
            .map(|after| at + 1 + after)
            .filter(|next| !decoded(&words[*next]).contains("://"));
        let host_of = |word: &str| {
            let word = decoded(word);
            let last = word.rfind('@');
            // An image's digest is no host: the host is after the `@` before it.
            last.filter(|sign| is_digest(&word[*sign..]))
                .and_then(|sign| word[..sign].rfind('@'))
                .or(last)
                .map(|sign| word[sign..].to_owned())
                .unwrap_or_default()
        };
        match next {
            Some(next)
                if !hosted
                    || next == at + 1
                    || words[next].contains("…@")
                    || words[next].starts_with('@') =>
            {
                let host = host_of(&words[next]);
                words[at] = format!("{opened}…");
                words[next] = format!("…{host}");
                words.drain(at + 1..next);
                at += 2;
            }
            None if !hosted => {
                words[at] = format!("{opened}…");
                at += 1;
            }
            _ => at += 1,
        }
    }
}

/// Whether `authority`, what follows `://` up to its first `/`, is a host and a port:
/// `host:digits` or `[address]:digits`, the digits possibly none.
fn is_host_and_port(authority: &str) -> bool {
    let (host, port) = match authority.strip_prefix('[') {
        Some(bracketed) => match bracketed.split_once(']') {
            Some((_, "")) => return true,
            Some((_, after)) => match after.strip_prefix(':') {
                Some(port) => ("[]", port),
                None => return false,
            },
            None => return false,
        },
        None => match authority.split_once(':') {
            Some(parts) => parts,
            None => return true,
        },
    };
    !host.is_empty() && !host.contains(':') && port.bytes().all(|byte| byte.is_ascii_digit())
}

/// [`without_userinfo`] of the one word `word`, as it is written.
fn without_userinfo_in(word: &str) -> String {
    let Some(at) = word.rfind('@') else {
        return word.to_owned();
    };
    // An image's digest (`name[:tag]@sha256:<64 hex>`) is kept: no host is spelled that way. The
    // address before it may have a user of its own.
    if is_digest(&word[at..]) {
        return format!("{}{}", without_userinfo_in(&word[..at]), &word[at..]);
    }
    if let Some(scheme) = word.find("://").filter(|scheme| scheme + 3 <= at) {
        return format!("{}…{}", &word[..scheme + 3], &word[at..]);
    }
    let (before, after) = word.split_at(at);
    // A name and a password (`name:…@`) is a user's, whatever the password holds: one at the
    // word's start, or one after a path's last `/`. Anything else before its `@` names a path
    // or a registry.
    let whole = before
        .split_once(':')
        .is_some_and(|(name, _)| !name.is_empty() && !name.contains('/'));
    let after_a_path = before.rsplit_once('/').filter(|(_, last)| {
        last.split_once(':')
            .is_some_and(|(name, _)| !name.is_empty())
    });
    if !whole && after_a_path.is_none() && (before.is_empty() || before.contains('/')) {
        return word.to_owned();
    }
    // Keep what opens the word (a quote, a bracket, a path): only the name itself goes.
    let first_letter = || {
        before
            .char_indices()
            .find(|(_, ch)| ch.is_alphanumeric())
            .map_or(before.len(), |(at, _)| at)
    };
    let opens = if whole {
        first_letter()
    } else {
        after_a_path.map_or_else(first_letter, |(path, _)| path.len() + 1)
    };
    format!("{}…{after}", &before[..opens])
}

/// Whether `after`, a word from its `@` on, is a digest at its full length, in either case:
/// `@sha256:` and 64 hex digits, `@sha384:` and 96, or `@sha512:` and 128, then at most the
/// punctuation that ends a sentence or a quote.
fn is_digest(after: &str) -> bool {
    let lower = after.to_ascii_lowercase();
    [("@sha256:", 64), ("@sha384:", 96), ("@sha512:", 128)]
        .iter()
        .any(|(algorithm, length)| {
            lower.strip_prefix(algorithm).is_some_and(|rest| {
                rest.len() >= *length
                    && rest.as_bytes()[..*length].iter().all(u8::is_ascii_hexdigit)
                    && rest.as_bytes()[*length..]
                        .iter()
                        .all(u8::is_ascii_punctuation)
            })
        })
}
