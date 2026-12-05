// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Where a source names a function it must not reach**, read as Rust's tokens: comments,
//! strings and character literals left out, a name matched as a whole word wherever it stands
//! (called, passed as a value, or imported under another name), and each place told by the
//! function whose body holds it, or `use` for an import.

/// **A function looked for**: its module, `""` where the name alone is enough to tell it, and
/// its name. `("manifest", "again")` is `manifest::again`, since `again` alone is any word.
pub(super) type Sought = (&'static str, &'static str);

/// How `sought` is written in a finding and in `MAY_CALL`.
pub(super) fn said(sought: Sought) -> String {
    match sought {
        ("", name) => name.to_owned(),
        (module, name) => format!("{module}::{name}"),
    }
}

/// **Each place in `source` that names one of `sought`**: its line, what it named, and where:
/// the function whose body holds it, `use` for an import, or `""` outside any function (a
/// `macro_rules!`, a static's closure, a const).
pub(super) fn named_in(source: &str, sought: &[Sought]) -> Vec<(usize, String, String)> {
    let tokens = tokens_of(&blanked(source));
    let mut found = Vec::new();
    // Each open function: its name and the depth of braces its body opened at.
    let mut bodies: Vec<(String, usize)> = Vec::new();
    // A function named whose body has not opened yet, with the bracket depth it was named at.
    let mut pending: Option<(String, usize)> = None;
    let (mut braces, mut brackets) = (0usize, 0usize);
    // The import being read: the line it began on, and its tokens.
    let mut import: Option<(usize, Vec<String>)> = None;
    let mut at = 0;
    while at < tokens.len() {
        let (line, token) = (tokens[at].0, tokens[at].1.as_str());
        if let Some((_, words)) = import.as_mut() {
            if token == ";" {
                let (start, words) = import.take().expect("an import");
                for one in sought {
                    if imports(&words, *one) {
                        found.push((start, said(*one), "use".to_owned()));
                    }
                }
            } else {
                words.push(token.to_owned());
            }
            at += 1;
            continue;
        }
        let within = pending
            .as_ref()
            .map(|(name, _)| name.clone())
            .or_else(|| bodies.last().map(|(name, _)| name.clone()))
            .unwrap_or_default();
        match token {
            // An import where a statement starts: never `use<'a>` in a type.
            "use"
                if at == 0
                    || matches!(
                        tokens[at - 1].1.as_str(),
                        ";" | "{" | "}" | "pub" | ")" | "]"
                    ) =>
            {
                import = Some((line, Vec::new()));
            }
            "fn" => {
                if let Some((_, name)) = tokens.get(at + 1).filter(|(_, next)| is_word(next)) {
                    pending = Some((name.clone(), brackets));
                }
            }
            "(" | "[" => brackets += 1,
            ")" | "]" => brackets = brackets.saturating_sub(1),
            ";" if pending.as_ref().is_some_and(|(_, at)| *at == brackets) => pending = None,
            "{" => {
                if let Some((name, _)) = pending.take() {
                    bodies.push((name, braces));
                }
                braces += 1;
            }
            "}" => {
                braces = braces.saturating_sub(1);
                if bodies.last().is_some_and(|(_, opened)| *opened == braces) {
                    bodies.pop();
                }
            }
            _ => {
                for one in sought {
                    if names_at(&tokens, at, *one) {
                        found.push((line, said(*one), within.clone()));
                    }
                }
            }
        }
        at += 1;
    }
    found
}

/// Whether the tokens from `at` name `sought`: its name as a word, after `module ::` where it
/// has a module.
fn names_at(tokens: &[(usize, String)], at: usize, sought: Sought) -> bool {
    let word = |n: usize| tokens.get(n).map(|(_, token)| token.as_str());
    match sought {
        ("", name) => word(at) == Some(name),
        (module, name) => {
            word(at) == Some(module) && word(at + 1) == Some("::") && word(at + 2) == Some(name)
        }
    }
}

/// Whether an import's tokens bring `sought` in, under its name or another: the name itself
/// (its module named in the same import, where it has one), or its module renamed or opened
/// whole (`manifest as m`, `manifest::*`), after which a bare call could not be told.
fn imports(words: &[String], sought: Sought) -> bool {
    let has = |word: &str| words.iter().any(|one| one == word);
    match sought {
        ("", name) => has(name),
        (module, name) => {
            let renamed_or_opened = words.windows(3).any(|three| {
                three[0] == module && (three[1] == "as" || (three[1] == "::" && three[2] == "*"))
            });
            has(module) && (has(name) || renamed_or_opened)
        }
    }
}

fn is_word(token: &str) -> bool {
    token
        .chars()
        .next()
        .is_some_and(|c| c.is_alphabetic() || c == '_')
}

/// `source`'s tokens with their lines: each word, `::`, and each other mark alone.
fn tokens_of(code: &str) -> Vec<(usize, String)> {
    let mut tokens = Vec::new();
    for (n, line) in code.lines().enumerate() {
        let chars: Vec<char> = line.chars().collect();
        let mut at = 0;
        while at < chars.len() {
            let c = chars[at];
            if c.is_alphanumeric() || c == '_' {
                let start = at;
                while at < chars.len() && (chars[at].is_alphanumeric() || chars[at] == '_') {
                    at += 1;
                }
                tokens.push((n + 1, chars[start..at].iter().collect()));
                continue;
            }
            if c == ':' && chars.get(at + 1) == Some(&':') {
                tokens.push((n + 1, "::".to_owned()));
                at += 2;
                continue;
            }
            if !c.is_whitespace() {
                tokens.push((n + 1, c.to_string()));
            }
            at += 1;
        }
    }
    tokens
}

/// **`source` with every comment, string and character literal made spaces**, its lines kept,
/// so what is left is code. A lifetime (`'a`) is code.
fn blanked(source: &str) -> String {
    let chars: Vec<char> = source.chars().collect();
    let mut out = String::with_capacity(source.len());
    let blank = |out: &mut String, c: char| out.push(if c == '\n' { '\n' } else { ' ' });
    let mut at = 0;
    while at < chars.len() {
        let c = chars[at];
        let next = chars.get(at + 1).copied();
        // A line comment, doc comments among them.
        if c == '/' && next == Some('/') {
            while at < chars.len() && chars[at] != '\n' {
                at += 1;
            }
            continue;
        }
        // A block comment, nested ones counted.
        if c == '/' && next == Some('*') {
            let mut depth = 0usize;
            while at < chars.len() {
                if chars[at] == '/' && chars.get(at + 1) == Some(&'*') {
                    depth += 1;
                    blank(&mut out, ' ');
                    blank(&mut out, ' ');
                    at += 2;
                } else if chars[at] == '*' && chars.get(at + 1) == Some(&'/') {
                    depth -= 1;
                    blank(&mut out, ' ');
                    blank(&mut out, ' ');
                    at += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    blank(&mut out, chars[at]);
                    at += 1;
                }
            }
            continue;
        }
        // A raw string: `r"…"`, `r#"…"#`, `br"…"`, with as many `#` as it opened with.
        let raw_at = if c == 'b' && next == Some('r') {
            at + 1
        } else {
            at
        };
        let before_is_word = at > 0 && (chars[at - 1].is_alphanumeric() || chars[at - 1] == '_');
        if chars[raw_at] == 'r' && !before_is_word {
            let mut hashes = 0;
            while chars.get(raw_at + 1 + hashes) == Some(&'#') {
                hashes += 1;
            }
            if chars.get(raw_at + 1 + hashes) == Some(&'"') {
                let mut end = raw_at + 2 + hashes;
                loop {
                    if end >= chars.len() {
                        break;
                    }
                    if chars[end] == '"' && (1..=hashes).all(|h| chars.get(end + h) == Some(&'#')) {
                        end += 1 + hashes;
                        break;
                    }
                    end += 1;
                }
                for one in &chars[at..end.min(chars.len())] {
                    blank(&mut out, *one);
                }
                at = end;
                continue;
            }
        }
        // A string.
        if c == '"' {
            blank(&mut out, c);
            at += 1;
            while at < chars.len() && chars[at] != '"' {
                if chars[at] == '\\' {
                    blank(&mut out, chars[at]);
                    at += 1;
                }
                if at < chars.len() {
                    blank(&mut out, chars[at]);
                    at += 1;
                }
            }
            if at < chars.len() {
                blank(&mut out, chars[at]);
                at += 1;
            }
            continue;
        }
        // A character literal, never a lifetime: `'x'`, `'\n'`, `'\u{1F600}'`.
        if c == '\'' {
            let end = if next == Some('\\') {
                (at + 3..chars.len()).find(|n| chars[*n] == '\'')
            } else if chars.get(at + 2) == Some(&'\'') {
                Some(at + 2)
            } else {
                None
            };
            if let Some(end) = end {
                for one in &chars[at..=end] {
                    blank(&mut out, *one);
                }
                at = end + 1;
                continue;
            }
        }
        out.push(c);
        at += 1;
    }
    out
}
