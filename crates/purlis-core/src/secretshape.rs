// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Does this text look like it holds a credential? A port of `charter/hooks.py`'s
//! `_secret_kind` and what it needs.
//!
//! It answers with a KIND — `"JWT"`, `"AWS access key"` — and never with the value, because
//! every caller of it prints the answer. `charter save` is the caller ported here: a staged
//! memory or ref file whose text matches is a commit charter refuses to make, since a memory
//! is pushed to a shared repository and a secret in one is disclosed the moment it lands.
//!
//! **The rules are Python's, character for character, except the departures listed below**, so
//! the two implementations refuse the same files. The ones worth naming:
//!
//! - **The credential-assignment rule is a shape, not a dictionary.** `token: <six or more
//!   non-blank characters>` is a hit whatever the value is — which is why the exemption below
//!   exists at all.
//! - **A vault REFERENCE is not a credential.** `token: "vault:forge/gh"` names where a
//!   secret lives; refusing it would refuse charter's own documented remedy. The exemption is
//!   narrow on purpose: every slot of the reference must be a NAME, so a live token inlined
//!   where a reference was meant (`vault:forge/ghp_…`, or a 40-character hex run) is an
//!   ordinary assignment again.
//! - **A variable's NAME is not a credential either**, and here this module leaves Python's
//!   rules on purpose. `token = DEPLOY_TOKEN` says which variable or vault entry carries a
//!   token; a note that maps one to the other holds identifiers and no value, and refusing it
//!   stopped a project's save over a sentence. The exemption is as narrow as the reference's
//!   ([`variable_name_len`], [`is_a_variable_name`]): capitals, digits and underscores, in
//!   words, one of which is a word a credential's name carries, standing alone as the value's
//!   first word. The line is read on from the end of the name, so it excuses nothing after it.
//! - **Nor is a code expression** (#6292): `token = std::env::var(…)?`, `api_key =
//!   os.getenv(…)`, `token = cfg.token`, `token=$(gh auth token)` say where a credential comes
//!   from, in a script or a patch that must match its source byte for byte
//!   ([`code_expression_len`]). A literal anywhere in one that reads as a value — a quoted
//!   argument, a segment, a fallback — keeps the assignment refused.
//! - **A value is on the keyword's line, or alone on the next** (#7628). Python's `\s` after the
//!   `:` or `=` crosses line breaks, so prose ending in `token:` took the first word of the
//!   line below as its value. Here the blanks stop at `\n`, and the rule crosses one break only
//!   when the next line, trimmed, is a single word that reads as a value
//!   ([`looks_like_a_value`]): a Markdown `Password:` over its secret, a YAML key over a plain
//!   scalar. A shell line below prose is not that.
//!
//! # Why the lookahead is gone and the match is still Python's
//!
//! Python's rule is `…[:=]\s*(?=['"]?\S{6,})(?P<value>[^\n]*)`, whose `\s` crosses any number of
//! line breaks (a departure, below). `regex` has no lookahead, and
//! rewriting it as "match, then test the value in code" is **not** equivalent: the rewritten
//! pattern consumes the whole line at a position Python rejected, so a real assignment later
//! on the same line would never be reached (`token: x  password: hunter2s`). So the length
//! test is folded into the pattern instead — `(?P<value>\S{6}[^\n]*)` — where a position that
//! fails it is not a match at all and the search carries on from the next character, exactly
//! as `finditer` does. `['"]?` is dropped with it because it never changed an answer: a
//! leading quote is itself non-blank, so the run it starts is at least as long as the run
//! after it, and `\S{6,}` was the whole test.
//!
//! # The three character classes `regex` and CPython disagree about, and what is done here
//!
//! "Character for character" was true of the *pattern text* and false of what it matched.
//! `\s`, `\S`, `\b` and `(?i)` all mean something different in `regex` than in CPython's `re`
//! on a `str`, and M3 found five live divergences across the three of them — **two of them
//! misses**, where this module answered `None` for a line the Python charter refuses, and
//! three false refusals. Each is closed below with a
//! predicate that was swept over all 1,112,064 non-surrogate codepoints against CPython
//! itself rather than argued from the documentation of either engine:
//!
//! - **`\s`**: CPython's is Unicode `White_Space` **plus U+001C–U+001F**, the four separator
//!   controls (and it is exactly `str.isspace()`, so `rstrip` carries the same four).
//!   `regex`'s is `White_Space` alone. (One deliberate departure the other way: `BLANK` stops at
//!   `\n`, which Python's `\s` does not; see the list of departures above.) [`crate::memstore::is_python_space`] already existed
//!   for this, with a docstring saying the difference is not cosmetic; this module called
//!   `\s` and `trim_end()` anyway. Closed by `BLANK`/`NOT_SPACE` and by `py_rstrip`.
//! - **`\b`**: `regex`'s word character is UTS#18's, which counts a combining mark, a
//!   variation selector and ZWJ as word characters; CPython's is `str.isalnum() or '_'`,
//!   which counts none of them. So `⚠️token: hunter2is` — U+FE0F is `Mn` — had **no word
//!   boundary** in front of `token` here and one in Python: charter refused the line and
//!   charter-app did not. The leading `\b` is therefore gone from the pattern and asked in
//!   code by `is_python_word`, whose class was measured equal to CPython's `\w`.
//! - **`(?i)`**: CPython folds through the simple lowercase mapping plus `_casefix`'s extra
//!   cases; `regex` uses Unicode simple case folding. Swept over every letter of the keyword
//!   set, the two differ for exactly three characters — U+0130 `İ` and U+0131 `ı` (both fold
//!   to `i` for CPython and neither for `regex`), and U+212A `K` and U+017F `ſ` (which both
//!   engines fold). So only `i` needs help, and only where the keywords spell one.
//!
//! The trailing `\b` is kept and is inert either way: what follows the keyword in this
//! pattern is `BLANK*[:=]`, and every character either class can match is a non-word
//! character to both engines, so the boundary is present in both or the match fails in both.

use std::sync::OnceLock;

use regex::Regex;

/// One NAME inside a vault reference: a vault, a key, an item, a field, a path segment.
const REFERENCE_SLOT: &str = r"[A-Za-z0-9_][A-Za-z0-9._-]*";

/// The most characters ALL the names of one reference may hold together and still be read as
/// names. Python's `_REFERENCE_NAMES_MAX`, and the reasoning is there: vault and key names are
/// short words, and the credentials this rule exists for are long random runs.
const REFERENCE_NAMES_MAX: usize = 32;

/// Prefixes that mark a name as a credential whatever its length, so a short or truncated
/// token cannot pass as a vault name, and that mark a bare token as a credential wherever it
/// stands ([`prefixed_token`]). Python's `_CREDENTIAL_PREFIXES` in its order, then the
/// documented prefixes it lacked, each from its provider's own documentation:
///
/// - GitHub, "GitHub's token formats" in
///   <https://docs.github.com/en/authentication/keeping-your-account-and-data-secure/about-authentication-to-github>:
///   `ghp_` a personal access token (classic), `gho_` an OAuth access token, `ghu_` a GitHub
///   App user access token, `ghs_` a GitHub App installation access token, `ghr_` a GitHub App
///   refresh token — each the prefix and 36 characters — and `github_pat_` a fine-grained
///   personal access token.
/// - GitLab, "Token prefixes" in <https://docs.gitlab.com/security/tokens/>: `glpat-` a
///   personal, impersonation, project or group access token, `gloas-` an OAuth application
///   secret, `gldt-` a deploy token, `glrt-` and `glrtr-` a runner authentication token,
///   `glcbt-` a CI/CD job token, `glptt-` a trigger token, `glft-` a feed token, `glimt-` an
///   incoming mail token, `glagent-` an agent for Kubernetes token, `glwt-` a workspace token,
///   `glsoat-` a SCIM token, `glffct-` a feature flags client token.
/// - Slack, <https://docs.slack.dev/authentication/tokens>: `xoxb-` a bot token, `xoxp-` a
///   user token, `xapp-` an app-level token (a rotating one is `xoxe.xapp-`), `xwfp-` a
///   workflow token.
const CREDENTIAL_PREFIXES: [&str; 36] = [
    "ghp_",
    "gho_",
    "ghu_",
    "ghs_",
    "ghr_",
    "github_pat_",
    "glpat-",
    "sk_live_",
    "sk_test_",
    "rk_live_",
    "sk-",
    "xoxa-",
    "xoxb-",
    "xoxp-",
    "xoxr-",
    "xoxs-",
    "AIza",
    "pypi-",
    "npm_",
    "hf_",
    "AKIA",
    "ASIA",
    "gloas-",
    "gldt-",
    "glrt-",
    "glrtr-",
    "glcbt-",
    "glptt-",
    "glft-",
    "glimt-",
    "glagent-",
    "glwt-",
    "glsoat-",
    "glffct-",
    "xapp-",
    "xwfp-",
];

/// CPython's `\S`.
const NOT_SPACE: &str = r"[^\s\x1c-\x1f]";

/// CPython's `\s`, spelled for `regex` (Unicode `White_Space` and the four separator controls it
/// adds; measured equal to `re`'s `\s` and to `str.isspace()` over every non-surrogate
/// codepoint), without `\n`: the blanks a credential assignment may have round its `:` or `=`.
/// A lone `\r` stays a blank, as it is to Python. The blanks never cross a line break; the one
/// break the rule crosses is the optional `next` group of [`assignment_pattern`], and
/// [`assignment_at`] keeps it only for a lone value (#7628).
const BLANK: &str = r"[[\s\x1c-\x1f]&&[^\n]]";

/// `i` as CPython's `(?i)` reads it: the letter, and the two Turkic spellings `regex`'s
/// simple case folding leaves out. Under `(?i)` this class is `{i, I, ı, İ}`, which is
/// exactly what `re.IGNORECASE` matches for `i`.
const I_CLASS: &str = "[iıİ]";

/// Which of [`checks`] a rule is, so a caller picks rules by what they are and not by how their
/// label is spelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rule {
    AgentMail,
    Jwt,
    PrivateKey,
    AwsKey,
    Assignment,
}

/// The id of the rule for a private key, whose finding is read from the text under its header
/// ([`private_keys`]).
pub const PRIVATE_KEY: &str = "private-key";

impl Rule {
    /// The rule's stable id, what an allowlist entry names.
    fn id(self) -> &'static str {
        match self {
            Self::AgentMail => "agentmail-key",
            Self::Jwt => "jwt",
            Self::PrivateKey => PRIVATE_KEY,
            Self::AwsKey => "aws-access-key",
            Self::Assignment => "credential-assignment",
        }
    }

    /// A credential and nothing else: what a code repository's save and a commit's scan ask,
    /// where the assignment rule would refuse `password: String` and a JWT is a test fixture.
    fn is_a_key(self) -> bool {
        matches!(self, Self::AgentMail | Self::PrivateKey | Self::AwsKey)
    }
}

/// A rule, its label, its pattern, and whether the pattern needs CPython's word boundary in
/// front of its match, which [`secret_kind`] asks rather than the engine. Only the keyword
/// rule has one.
type Check = (Rule, &'static str, String, bool);

/// The credential-assignment rule's words.
const ASSIGNMENT_LABEL: &str = "credential assignment";

/// The kinds, in the order they are asked. Python's `_SECRET_CHECKS`: the label of the FIRST
/// rule that hits anywhere in the text wins, not the earliest hit in the text.
fn checks() -> [Check; 5] {
    [
        (
            Rule::AgentMail,
            "AgentMail key",
            r"am_us_[A-Za-z0-9]{4,}".to_owned(),
            false,
        ),
        (
            Rule::Jwt,
            "JWT",
            r"eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}".to_owned(),
            false,
        ),
        (
            Rule::PrivateKey,
            "private key (PEM)",
            r"-----BEGIN [A-Z ]*PRIVATE KEY-----".to_owned(),
            false,
        ),
        (
            Rule::AwsKey,
            "AWS access key",
            r"AKIA[0-9A-Z]{12,}".to_owned(),
            false,
        ),
        (
            Rule::Assignment,
            ASSIGNMENT_LABEL,
            assignment_pattern(&format!(r"{NOT_SPACE}{{6}}[^\n]*")),
            true,
        ),
    ]
}

/// The credential-assignment rule's pattern, with `value` for what its value group holds: a
/// keyword (the `key` group), `:` or `=`, and the value.
///
/// Built by concatenation, never with a line continuation: a raw string does not process `\`
/// at end of line, so a "continued" pattern carries a literal backslash-newline into the regex.
/// `reference()` below learned the same thing.
fn assignment_pattern(value: &str) -> String {
    [
        r"(?i)(?P<key>password|passwd|ap".to_owned(),
        format!("{I_CLASS}[_-]?key|ap{I_CLASS}key"),
        r"|secret|token)\b".to_owned(),
        format!("{BLANK}*[:=]{BLANK}*(?P<next>\n{BLANK}*)?"),
        format!("(?P<value>{value})"),
    ]
    .concat()
}

/// The credential-assignment rule up to the six characters that make its value one, and no
/// further: where an assignment starts, found without reading the rest of its line.
///
/// It matches at exactly the positions the whole rule does, since the rest of a line always
/// matches `[^\n]*`. [`secret_at`] walks a text with it because it reads a line on from the
/// middle (after a keyword inside a word, after a variable's name), and the whole rule would
/// read to the end of the line again from each of those: a line of many would cost its length
/// squared.
fn assignment_head() -> &'static Regex {
    static ONCE: OnceLock<Regex> = OnceLock::new();
    ONCE.get_or_init(|| {
        Regex::new(&assignment_pattern(&format!("{NOT_SPACE}{{6}}")))
            .expect("a pattern this module wrote")
    })
}

fn compiled() -> &'static [(Rule, &'static str, Regex, bool)] {
    static ONCE: OnceLock<Vec<(Rule, &'static str, Regex, bool)>> = OnceLock::new();
    ONCE.get_or_init(|| {
        checks()
            .into_iter()
            .map(|(rule, label, pattern, boundary)| {
                (
                    rule,
                    label,
                    Regex::new(&pattern).expect("a pattern this module wrote"),
                    boundary,
                )
            })
            .collect()
    })
}

/// Is `c` a word character to CPython's `re` on a `str`?
///
/// `str.isalnum() or c == '_'`, which a sweep of all 1,112,064 non-surrogate codepoints
/// found to be exactly `[\p{L}\p{N}_]` — zero disagreements in either direction. That is
/// why this is a general-category test and not `char::is_alphanumeric`, whose `Alphabetic`
/// half also holds `Other_Alphabetic` combining marks that CPython does not count.
fn is_python_word(c: char) -> bool {
    static ONCE: OnceLock<Regex> = OnceLock::new();
    let word =
        ONCE.get_or_init(|| Regex::new(r"^[\p{L}\p{N}_]$").expect("a pattern this module wrote"));
    let mut buffer = [0u8; 4];
    word.is_match(c.encode_utf8(&mut buffer))
}

/// CPython's `\b` immediately before `at`, where what follows is known to be a word
/// character (every keyword starts with an ASCII letter).
fn python_boundary_before(text: &str, at: usize) -> bool {
    text[..at]
        .chars()
        .next_back()
        .is_none_or(|c| !is_python_word(c))
}

/// The next character boundary after `at`, so a rejected position can be stepped over
/// without splitting a codepoint — `regex`'s `captures_at` takes byte offsets and a search
/// resumed inside one is not a search.
fn after_one_char(text: &str, at: usize) -> usize {
    at + text[at..].chars().next().map_or(1, char::len_utf8)
}

fn reference() -> &'static Regex {
    static ONCE: OnceLock<Regex> = OnceLock::new();
    ONCE.get_or_init(|| {
        // Built by concatenation rather than with a line continuation: a raw string does not
        // process `\` at end of line, so a "continued" pattern would carry a literal
        // backslash-newline into the regex.
        let slot = REFERENCE_SLOT;
        let alternatives = [
            format!(r"vault:(?P<vault>{slot})/(?P<key>{slot})"),
            // Either name the command line answers to (RN-3).
            format!(r"(?:charter|purlis) secret get (?P<cli_vault>{slot}) (?P<cli_key>{slot})"),
            format!(r"op://(?P<op_vault>{slot})/(?P<op_item>{slot})/(?P<op_field>{slot})"),
            format!(r"vault://(?P<path>{slot}(?:/{slot})*)#(?P<field>{slot})"),
        ]
        .join("|");
        Regex::new(&format!(
            "{}(?:{alternatives}){}",
            r#"\A['"`]?"#, r#"['"`]?\z"#
        ))
        .expect("a pattern this module wrote")
    })
}

/// Whether `value` is exactly a vault reference whose slots hold names, not a credential.
/// Python's `_names_where_a_credential_lives`.
fn names_where_a_credential_lives(value: &str) -> bool {
    let Some(caps) = reference().captures(value) else {
        return false;
    };
    let mut slots: Vec<&str> = [
        "vault",
        "key",
        "cli_vault",
        "cli_key",
        "op_vault",
        "op_item",
        "op_field",
        "field",
    ]
    .into_iter()
    .filter_map(|name| caps.name(name).map(|m| m.as_str()))
    .collect();
    if let Some(path) = caps.name("path") {
        slots.extend(path.as_str().split('/'));
    }
    slots.iter().map(|s| s.len()).sum::<usize>() <= REFERENCE_NAMES_MAX
        && !slots
            .iter()
            .any(|s| CREDENTIAL_PREFIXES.iter().any(|p| s.starts_with(p)))
}

/// The most characters a variable's name may hold and still be read as one. Names a shell,
/// a CI system or a vault gives a credential are a few words; a key in capitals is longer.
const VARIABLE_NAME_MAX: usize = 64;

/// The most characters one word of a variable's name may hold.
const VARIABLE_WORD_MAX: usize = 20;

/// The most digits a variable's name may hold altogether (`S3`, `OAUTH2`, `V2`). A key in
/// capitals and digits holds more.
const VARIABLE_DIGITS_MAX: usize = 4;

/// The words one of which a name must hold to be read as the name of a credential: what the
/// variable or vault entry is said to carry. `SUMMER_2024` and `CHANGE_ME_NOW` hold none, and
/// stay values.
const CREDENTIAL_WORDS: [&str; 20] = [
    "TOKEN",
    "TOKENS",
    "SECRET",
    "SECRETS",
    "KEY",
    "KEYS",
    "APIKEY",
    "PASSWORD",
    "PASSWORDS",
    "PASSWD",
    "PASSPHRASE",
    "PASS",
    "PWD",
    "PAT",
    "CREDENTIAL",
    "CREDENTIALS",
    "CREDS",
    "AUTH",
    "BEARER",
    "JWT",
];

/// Whether `name` is the name of a variable or vault entry that carries a credential, and not
/// a credential: capitals, digits and underscores, starting with a capital; two or more words
/// parted by single underscores, each of at most [`VARIABLE_WORD_MAX`] characters; at most
/// [`VARIABLE_NAME_MAX`] characters and [`VARIABLE_DIGITS_MAX`] digits; one word of
/// [`CREDENTIAL_WORDS`]; and no issuer's prefix in front ([`CREDENTIAL_PREFIXES`], as written:
/// the ones in capitals are AWS's).
///
/// **No word is a number alone.** A credential word with a number after it (a word and a
/// year, a word and a count) is how a person writes a password in capitals, and a name
/// carries its digits inside a word (`S3`, `OAUTH2`, `V2`).
///
/// So a run of capitals and digits with no underscore (a key in upper-case hex or base32) is
/// not a name, and neither is anything holding a lower-case letter.
fn is_a_variable_name(name: &str) -> bool {
    let words = || name.split('_');
    name.len() <= VARIABLE_NAME_MAX
        && name.bytes().next().is_some_and(|b| b.is_ascii_uppercase())
        && name
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
        && words().count() >= 2
        && words().all(|word| (1..=VARIABLE_WORD_MAX).contains(&word.len()))
        && words().all(|word| !word.bytes().all(|b| b.is_ascii_digit()))
        && name.bytes().filter(u8::is_ascii_digit).count() <= VARIABLE_DIGITS_MAX
        && words().any(|word| CREDENTIAL_WORDS.contains(&word))
        && !CREDENTIAL_PREFIXES
            .iter()
            .any(|prefix| name.starts_with(prefix))
}

/// How many bytes of `value`, the start of an assignment's value, are a variable's name and
/// what is written round it, or `None` when the value does not start with one standing alone.
///
/// The name ([`is_a_variable_name`]) may be written as a shell writes a variable (`$NAME`,
/// `${NAME}`), in one pair of quotes or backticks, with one closing quote or backtick after it
/// (the one that closes the assignment in a sentence), and with up to three of `,` `.` `;` `)`
/// after that. Then the word must end: at the end of the text or at a blank. Anything else
/// written straight after the name makes it one value with the name (`DEPLOY_TOKEN-x9…`), and
/// a name that is itself given a value (`DEPLOY_TOKEN = …`) is not this assignment's value.
///
/// And the word after it on the line must not read as a value ([`looks_like_a_value`]).
///
/// Only the start of `value` is read: at most the name's cap, the blanks after the word, and
/// the next word up to its own cap.
fn variable_name_len(value: &str) -> Option<usize> {
    const QUOTES: &[u8; 3] = b"'\"`";
    let bytes = value.as_bytes();
    let mut at = 0;
    let opened = bytes.first().copied().filter(|b| QUOTES.contains(b));
    at += usize::from(opened.is_some());
    let braced = bytes[at..].starts_with(b"${");
    if braced {
        at += 2;
    } else if bytes.get(at) == Some(&b'$') {
        at += 1;
    }
    let start = at;
    while at - start <= VARIABLE_NAME_MAX
        && bytes
            .get(at)
            .is_some_and(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || *b == b'_')
    {
        at += 1;
    }
    if !is_a_variable_name(&value[start..at]) {
        return None;
    }
    if braced {
        if bytes.get(at) != Some(&b'}') {
            return None;
        }
        at += 1;
    }
    match (opened, bytes.get(at)) {
        // A quote that opened the value closes it right after the name, or the value is more
        // than the name.
        (Some(quote), Some(next)) if *next == quote => at += 1,
        (Some(_), _) => return None,
        (None, Some(next)) if QUOTES.contains(next) => at += 1,
        (None, _) => {}
    }
    let mut marks = 0;
    while marks < 3
        && bytes
            .get(at)
            .is_some_and(|b| matches!(b, b',' | b'.' | b';' | b')'))
    {
        at += 1;
        marks += 1;
    }
    // Every byte read so far is ASCII, so `at` is a character boundary.
    let after = &value[at..];
    if after
        .chars()
        .next()
        .is_some_and(|c| !crate::memstore::is_python_space(c))
    {
        return None;
    }
    let next = after.trim_start_matches([' ', '\t']);
    let given_a_value = next.starts_with([':', '=']);
    (!given_a_value && !looks_like_a_value(next)).then_some(at)
}

/// The most trailing digits one word of a code identifier may end in (`sha256`, `oauth2`, `s3`).
/// A word that ends in more, or carries a digit anywhere else (`hunter2is`), is a value.
const CODE_WORD_DIGITS_MAX: usize = 3;

/// The most characters a segment of a code expression may hold with no underscore in it. A
/// longer run of letters and digits is a literal, however its case falls.
const CODE_SEGMENT_UNPARTED_MAX: usize = 23;

/// Whether `segment`, one identifier of a code expression (between `.`, `::` or `->`, or a
/// word of a call's arguments outside its quotes), reads as a name a program gives something
/// and not as a literal: at most [`VARIABLE_NAME_MAX`] characters, and
/// [`CODE_SEGMENT_UNPARTED_MAX`] when no underscore parts it; at most [`VARIABLE_DIGITS_MAX`]
/// digits, each word's (parted by underscores and by a capital after a small letter or a digit)
/// only at its end and at most [`CODE_WORD_DIGITS_MAX`] of them; and no issuer's prefix in
/// front ([`CREDENTIAL_PREFIXES`]). A number alone is a literal of code, and reads as one.
fn reads_as_an_identifier(segment: &str) -> bool {
    let bytes = segment.as_bytes();
    if bytes.iter().all(u8::is_ascii_digit) {
        return true;
    }
    let words_read_as_names = segment.split('_').all(|part| {
        let mut words = vec![0];
        for (at, pair) in part.as_bytes().windows(2).enumerate() {
            if !pair[0].is_ascii_uppercase() && pair[1].is_ascii_uppercase() {
                words.push(at + 1);
            }
        }
        words.push(part.len());
        words.windows(2).all(|span| {
            let word = &part.as_bytes()[span[0]..span[1]];
            let digits = word.iter().rev().take_while(|b| b.is_ascii_digit()).count();
            digits <= CODE_WORD_DIGITS_MAX
                && word[..word.len() - digits]
                    .iter()
                    .all(|b| !b.is_ascii_digit())
        })
    });
    segment.len() <= VARIABLE_NAME_MAX
        && (segment.len() <= CODE_SEGMENT_UNPARTED_MAX || segment.contains('_'))
        && bytes.iter().filter(|b| b.is_ascii_digit()).count() <= VARIABLE_DIGITS_MAX
        && words_read_as_names
        && !CREDENTIAL_PREFIXES
            .iter()
            .any(|prefix| segment.starts_with(prefix))
}

/// Whether `name`, a code expression's one identifier with nothing round it, is written as code
/// names a variable and a value is not: in snake case (`access_token`, two or more small-letter
/// words) or in camel case (`accessToken`, a small letter first and a capital after it). A
/// single word (`letmein`) or a capital first is no sign of code, and stays a value.
fn written_as_code(name: &str) -> bool {
    let bytes = name.as_bytes();
    let snake = name.split('_').count() >= 2
        && name.split('_').all(|word| {
            word.bytes().next().is_some_and(|b| b.is_ascii_lowercase())
                && word
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        });
    let camel = bytes.first().is_some_and(u8::is_ascii_lowercase)
        && bytes.iter().any(u8::is_ascii_uppercase)
        && bytes.iter().all(u8::is_ascii_alphanumeric);
    snake || camel
}

/// The end of the identifier that starts at `at`, when one does and it reads as one
/// ([`reads_as_an_identifier`]).
fn identifier_end(bytes: &[u8], at: usize) -> Option<usize> {
    if !bytes
        .get(at)
        .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_')
    {
        return None;
    }
    let end = at
        + bytes[at..]
            .iter()
            .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_')
            .count();
    // Every byte read is ASCII, so both ends are character boundaries.
    reads_as_an_identifier(std::str::from_utf8(&bytes[at..end]).ok()?).then_some(end)
}

/// The end of the bracketed part that opens at `at` (`(`, `[` or `{`), on its own line, when
/// what is inside reads as code: every quoted string's words not a value
/// ([`looks_like_a_value`]), and every run of letters, digits and underscores outside them an
/// identifier or a number ([`reads_as_an_identifier`]).
fn bracketed_end(value: &str, at: usize) -> Option<usize> {
    let bytes = value.as_bytes();
    let mut open = Vec::new();
    let mut i = at;
    while let Some(&b) = bytes.get(i) {
        match b {
            b'\n' => return None,
            b'(' | b'[' | b'{' => open.push(b),
            b')' | b']' | b'}' => {
                let closes = match b {
                    b')' => b'(',
                    b']' => b'[',
                    _ => b'{',
                };
                if open.pop() != Some(closes) {
                    return None;
                }
                if open.is_empty() {
                    return Some(i + 1);
                }
            }
            b'"' | b'\'' | b'`' => {
                let end = quoted_end(value, i)?;
                let inside = &value[i + 1..end - 1];
                if inside
                    .split(crate::memstore::is_python_space)
                    .any(looks_like_a_value)
                {
                    return None;
                }
                i = end;
                continue;
            }
            _ if b.is_ascii_alphanumeric() || b == b'_' => {
                let end = i + bytes[i..]
                    .iter()
                    .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_')
                    .count();
                if !reads_as_an_identifier(&value[i..end]) {
                    return None;
                }
                i = end;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// The end of the quoted string that opens at `at`, after its closing quote, on its own line;
/// a backslash escapes the character after it.
fn quoted_end(value: &str, at: usize) -> Option<usize> {
    let bytes = value.as_bytes();
    let quote = bytes[at];
    let mut i = at + 1;
    while let Some(&b) = bytes.get(i) {
        match b {
            b'\n' => return None,
            b'\\' => i += 1,
            _ if b == quote => return Some(i + 1),
            _ => {}
        }
        i += 1;
    }
    None
}

/// The end of the code expression that starts at `at`, and whether it is written as code:
/// an identifier with a member path (`.`, `?.`, `::`, `->`), a call, an index, `?` or `!`
/// after it; a shell variable (`$name`, `${name}`) or command substitution (`$(…)`); behind
/// `await`, `new`, `&` or `*`. An identifier with nothing round it is code only when it is
/// written as code names a variable ([`written_as_code`]).
fn expression_end(value: &str, mut at: usize) -> Option<(usize, bool)> {
    let bytes = value.as_bytes();
    let mut code = false;
    for keyword in ["await ", "new "] {
        if value[at..].starts_with(keyword) {
            at += keyword.len();
            code = true;
            break;
        }
    }
    while matches!(bytes.get(at), Some(b'&' | b'*')) {
        at += 1;
        code = true;
    }
    if value[at..].starts_with("$(") {
        return Some((bracketed_end(value, at + 1)?, true));
    }
    if value[at..].starts_with("${") {
        let end = identifier_end(bytes, at + 2)?;
        return (bytes.get(end) == Some(&b'}')).then_some((end + 1, true));
    }
    if bytes.get(at) == Some(&b'$') {
        at += 1;
        code = true;
    }
    let first = at;
    at = identifier_end(bytes, at)?;
    let alone = at;
    loop {
        let rest = &value[at..];
        if let Some(sep) = ["::", "->", "?.", "."]
            .iter()
            .find(|sep| rest.starts_with(**sep))
            && let Some(end) = identifier_end(bytes, at + sep.len())
        {
            at = end;
        } else if rest.starts_with(['(', '[']) {
            at = bracketed_end(value, at)?;
        } else if (rest.starts_with('?') && !rest.starts_with("??"))
            || (rest.starts_with('!') && !rest.starts_with("!="))
        {
            at += 1;
        } else {
            break;
        }
    }
    code |= at > alone || written_as_code(&value[first..alone]);
    Some((at, code))
}

/// How many bytes of `value`, the start of an assignment's value, are a code expression and
/// what is written round it, or `None` when the value does not start with one standing alone:
/// what a script or a patch assigns to a credential's name, which says where the credential
/// comes from and holds none (#6292).
///
/// The expression ([`expression_end`]) may be opened by a backtick (code in a sentence) or by a
/// double quote round a shell expansion (`"$(…)"`), closed again after it; it may be followed
/// by fallbacks (`or`, `||`, `??`), each another expression or a quoted string of fewer than
/// six non-blank characters, since a longer one is a value written in; and then, as after a
/// variable's name ([`variable_name_len`]), one closing quote, up to four of `,` `.` `;` `)`
/// `]` `}`, and the end of the word, with no value after it on the line.
///
/// A literal anywhere in it that reads as a value (a quoted argument, a segment, a word of a
/// command) keeps the whole assignment refused, and the line is read on from its end.
fn code_expression_len(value: &str) -> Option<usize> {
    let bytes = value.as_bytes();
    let opened = match (bytes.first(), bytes.get(1)) {
        (Some(b'`'), _) => Some(b'`'),
        (Some(b'"'), Some(b'$')) => Some(b'"'),
        _ => None,
    };
    let (mut at, code) = expression_end(value, usize::from(opened.is_some()))?;
    if !code {
        return None;
    }
    loop {
        let blanks = value[at..].len() - value[at..].trim_start_matches([' ', '\t']).len();
        let rest = &value[at + blanks..];
        let Some(op) = ["||", "??", "or "].iter().find(|op| rest.starts_with(**op)) else {
            break;
        };
        let operand = at + blanks + op.len();
        let operand = operand + value[operand..].len()
            - value[operand..].trim_start_matches([' ', '\t']).len();
        at = if bytes.get(operand).is_some_and(|b| b"'\"`".contains(b)) {
            let end = quoted_end(value, operand)?;
            let written = value[operand + 1..end - 1]
                .chars()
                .filter(|c| !crate::memstore::is_python_space(*c))
                .count();
            if written >= 6 {
                return None;
            }
            end
        } else {
            match expression_end(value, operand)? {
                (end, true) => end,
                (_, false) => return None,
            }
        };
    }
    match (opened, bytes.get(at)) {
        (Some(quote), Some(next)) if *next == quote => at += 1,
        (Some(_), _) => return None,
        (None, Some(next)) if b"'\"`".contains(next) => at += 1,
        (None, _) => {}
    }
    let mut marks = 0;
    while marks < 4
        && bytes
            .get(at)
            .is_some_and(|b| matches!(b, b',' | b'.' | b';' | b')' | b']' | b'}'))
    {
        at += 1;
        marks += 1;
    }
    // Every byte read outside a quoted string is ASCII, and a quoted string ends at its ASCII
    // quote, so `at` is a character boundary.
    let after = &value[at..];
    if after
        .chars()
        .next()
        .is_some_and(|c| !crate::memstore::is_python_space(c))
    {
        return None;
    }
    let next = after.trim_start_matches([' ', '\t']);
    let given_a_value = next.starts_with([':', '=']);
    (!given_a_value && !looks_like_a_value(next)).then_some(at)
}

/// The most characters of the word after a name that are read; a longer run is no word.
const NEXT_WORD_MAX: usize = 128;

/// Whether the word `text` starts with reads as a value and not as prose: eight or more
/// characters with a letter and a digit among them, twenty-four or more of the characters a
/// token is written in, or a run too long to be a word. A name with such a word straight after
/// it on its line (`DEPLOY_TOKEN x9f2k1…`) is not let through for the name's sake, so the
/// assignment is refused as it always was. Prose after a name is words.
fn looks_like_a_value(text: &str) -> bool {
    let (mut count, mut letter, mut digit, mut token) = (0, false, false, true);
    for c in text.chars() {
        if crate::memstore::is_python_space(c) {
            break;
        }
        if count == NEXT_WORD_MAX {
            return true;
        }
        count += 1;
        letter |= c.is_ascii_alphabetic();
        digit |= c.is_ascii_digit();
        token &= c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=' | '_' | '-');
    }
    (count >= 8 && letter && digit) || (count >= 24 && token)
}

/// Where `rule`'s pattern `rx` matches a credential in `text`, each match that
/// [`holds_its_key`], in order.
fn shapes_in<'t>(
    rule: Rule,
    rx: &'t Regex,
    text: &'t str,
) -> impl Iterator<Item = std::ops::Range<usize>> + 't {
    rx.find_iter(text)
        .filter(move |hit| holds_its_key(rule, text, hit.end()))
        .map(|hit| hit.range())
}

/// Each bare token behind an issuer's prefix in `text` ([`prefixed_token`]) but words behind
/// `sk-` ([`is_words_behind_sk`]), in order.
fn tokens_in(text: &str) -> impl Iterator<Item = std::ops::Range<usize>> + '_ {
    prefixed_token()
        .captures_iter(text)
        .filter_map(|caps| caps.name("token"))
        .filter(|hit| !is_words_behind_sk(hit.as_str()))
        .map(|hit| hit.range())
}

/// Whether a match of `rule` ending at `end` is a credential: always, but for a PEM header,
/// which is one only with key material after it ([`key_material_after`]).
fn holds_its_key(rule: Rule, text: &str, end: usize) -> bool {
    rule != Rule::PrivateKey || key_material_after(&text[end..])
}

/// How far after a PEM header its key material is looked for: past an encrypted key's own
/// headers, and a dozen lines of base64.
const KEY_MATERIAL_WITHIN: usize = 1024;

/// The shortest run of base64 that is key material. A key is written in lines of 64 or more; a
/// word in prose that long, in both cases and with a digit, is not one.
const KEY_MATERIAL_RUN: usize = 20;

/// The length from which a run of capitals and small letters alone is a key's material: longer
/// than any name in prose, and shorter than a line of a PEM.
const KEY_MATERIAL_LETTERS: usize = 40;

/// Whether what follows a PEM header is a private key's material (ADR 0141): before its `END`
/// line, a run of [`KEY_MATERIAL_RUN`] or more base64 characters with a capital, a small letter
/// and a digit, `+` or `/` among them. However the lines are broken, indented, quoted or
/// escaped, the runs are there.
///
/// **A header with nothing after it answers yes**: a scan that reads a line at a time sees a
/// key's header alone, and cannot say that the next line is prose.
fn key_material_after(rest: &str) -> bool {
    if rest.trim().is_empty() {
        return true;
    }
    key_runs(before_the_next_mark(head_of(rest, KEY_MATERIAL_WITHIN)))
        .next()
        .is_some()
}

/// `text` up to the next PEM mark in it, an `END` line's or another header's.
fn before_the_next_mark(text: &str) -> &str {
    let end = text.find("-----END").unwrap_or(text.len());
    &text[..text[..end].find("-----BEGIN").unwrap_or(end)]
}

/// The runs of base64 in `text` that read as a private key's material: [`KEY_MATERIAL_RUN`]
/// characters or more, with a capital, a small letter and a digit, `+` or `/` among them, or
/// [`KEY_MATERIAL_LETTERS`] or more with a capital and a small letter. A `+` in front is left out,
/// so a line a diff adds is the run its file holds.
fn key_runs(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=')))
        .map(|run| run.trim_start_matches('+'))
        .filter(|run| {
            run.len() >= KEY_MATERIAL_RUN
                && run.bytes().any(|b| b.is_ascii_uppercase())
                && run.bytes().any(|b| b.is_ascii_lowercase())
                && (run.len() >= KEY_MATERIAL_LETTERS
                    || run
                        .bytes()
                        .any(|b| b.is_ascii_digit() || matches!(b, b'+' | b'/')))
        })
}

/// A private key a text holds as written: its header, and the material under it.
#[derive(Clone, PartialEq, Eq)]
pub struct PrivateKey {
    /// The rule and kind every scan names it by.
    pub rule: &'static str,
    pub kind: &'static str,
    /// Its lines, from 1: the header's, and the last its material was read from.
    pub lines: std::ops::RangeInclusive<usize>,
    /// Each run of its material: private, since a caller only asks whether it is the same.
    runs: Vec<String>,
    value: String,
}

impl PrivateKey {
    /// Its fingerprint, over its material ([`key_material`]): the one every scan names it by, so
    /// an allowlist entry lets one key through all of them and no other key with its header.
    pub fn fingerprint(&self) -> String {
        crate::scanallow::fingerprint(&self.value)
    }

    /// Each run of its material, by hash.
    pub fn runs(&self) -> impl Iterator<Item = String> + '_ {
        self.runs
            .iter()
            .map(|run| crate::scanallow::fingerprint(run))
    }
}

/// **Every private key `text` holds as written**, in order: a PEM header with key material after
/// it. What a scan that reads a line at a time asks the whole text, since a line shows a key's
/// header and not whose key it is.
pub fn private_keys(text: &str) -> Vec<PrivateKey> {
    let mut out = Vec::new();
    // Counted on from the last key, so a text of many is read once.
    let (mut at, mut line) = (0, 1);
    let lines_in = |part: &str| part.bytes().filter(|b| *b == b'\n').count();
    for &(rule, kind, ref rx, _) in compiled() {
        if rule != Rule::PrivateKey {
            continue;
        }
        for span in shapes_in(rule, rx, text) {
            line += lines_in(&text[at..span.start]);
            at = span.start;
            let body = key_body(&text[span.start..]);
            out.push(PrivateKey {
                rule: rule.id(),
                kind,
                lines: line..=line + lines_in(body.trim_end()),
                runs: key_runs(body).map(str::to_owned).collect(),
                value: key_material(&text[span.start..]),
            });
        }
    }
    out
}

/// Whether `line` may be a line of a private key: its header, however it is spelled, or a run of
/// its material with nothing beside it but punctuation and a `\\n`.
pub fn may_be_of_a_key(line: &str) -> bool {
    if line.contains("PRIVATE KEY") {
        return true;
    }
    let Some(run) = key_runs(line).next() else {
        return false;
    };
    let at = run.as_ptr() as usize - line.as_ptr() as usize;
    let beside = |part: &str| {
        !part
            .replace("\\n", "")
            .replace("\\r", "")
            .contains(|c: char| c.is_alphanumeric())
    };
    beside(&line[..at]) && beside(&line[at + run.len()..])
}

/// The start of `text`, at most `most` bytes, ending between two characters.
fn head_of(text: &str, most: usize) -> &str {
    let mut to = text.len().min(most);
    while !text.is_char_boundary(to) {
        to -= 1;
    }
    &text[..to]
}

/// Whether `token`, a match of [`prefixed_token`], is `sk-` and hyphenated words, such as a
/// link's name (`sk-` and `11-org-skill-trust`), and no key (ADR 0141): three or more parts between its
/// hyphens, each a plain word ([`reads_as_a_word`]), a number of up to four digits, or up to
/// three letters and up to three digits (`v2`, `w4`); and two or more of them words of three
/// letters or more.
///
/// Every key an issuer writes behind `sk-` holds a random run, whose part is none of these: it
/// has a capital, or a longer mix of letters and digits. A UUID's hyphens part it as words are
/// parted, and its eight and twelve hex digits are such a mix.
fn is_words_behind_sk(token: &str) -> bool {
    let Some(body) = token.strip_prefix("sk-") else {
        return false;
    };
    let parts = || body.split('-').filter(|part| !part.is_empty());
    let short = |part: &str| {
        let letters = part.bytes().take_while(u8::is_ascii_lowercase).count();
        let most = if letters == 0 { 4 } else { 3 };
        letters <= 3
            && (1..=most).contains(&(part.len() - letters))
            && part.bytes().skip(letters).all(|b| b.is_ascii_digit())
    };
    let word = |part: &str| part.bytes().all(|b| b.is_ascii_lowercase()) && reads_as_a_word(part);
    parts().count() >= 3
        && parts().all(|part| word(part) || short(part))
        && parts().filter(|part| part.len() >= 3 && word(part)).count() >= 2
}

/// The most letters of one word. A longer run of letters is a literal, not a word.
const WORD_MAX: usize = 14;

/// Whether `word` reads as a word a person writes: letters only, up to [`WORD_MAX`], in small
/// letters, capitals or with a capital first; and of four letters or more, with a vowel and no
/// more than four consonants together. A run of random letters fails one of these nearly always.
fn reads_as_a_word(word: &str) -> bool {
    let bytes = word.as_bytes();
    let small_after = bytes.iter().skip(1).all(u8::is_ascii_lowercase);
    let capitals = bytes.iter().all(u8::is_ascii_uppercase);
    if !(1..=WORD_MAX).contains(&bytes.len())
        || !bytes.iter().all(u8::is_ascii_alphabetic)
        || !(small_after || capitals)
    {
        return false;
    }
    let (mut run, mut longest, mut vowel) = (0, 0, false);
    for b in bytes {
        if b"aeiouy".contains(&b.to_ascii_lowercase()) {
            vowel = true;
            run = 0;
        } else {
            run += 1;
            longest = longest.max(run);
        }
    }
    bytes.len() < 4 || (vowel && longest <= 4)
}

/// Whether `name` is a plain word, a colour's name or a design token's: up to eight parts
/// between `-` and `.`, each [`reads_as_a_word`], half of them or more of four letters or more,
/// with a shade (`50`, `100` … `950`) allowed at its end (`blue-500`); and no issuer's prefix in
/// front. Four or more parts of four letters each are how an app password is written, and are
/// not words.
fn reads_as_words(name: &str) -> bool {
    let mut parts: Vec<&str> = name.split(['-', '.']).collect();
    let shade = |part: &str| {
        matches!(part.len(), 2 | 3)
            && part.bytes().all(|b| b.is_ascii_digit())
            && !part.starts_with('0')
            && (part.ends_with("50") || part.ends_with("00"))
    };
    if parts.len() >= 2 && parts.last().is_some_and(|last| shade(last)) {
        parts.pop();
    }
    let long = parts.iter().filter(|part| part.len() >= 4).count();
    (1..=8).contains(&parts.len())
        && parts.iter().all(|part| reads_as_a_word(part))
        && long * 2 >= parts.len()
        && !(parts.len() >= 4 && parts.iter().all(|part| part.len() == 4))
        && !CREDENTIAL_PREFIXES
            .iter()
            .any(|prefix| name.starts_with(prefix))
}

/// Whether `value` is a colour as a style writes it: `#` and three, four, six or eight hex
/// digits, or a custom property's name, alone or in `var(…)`.
fn is_a_colour(value: &str) -> bool {
    if let Some(hex) = value.strip_prefix('#') {
        return matches!(hex.len(), 3 | 4 | 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit());
    }
    let name = value
        .strip_prefix("var(")
        .and_then(|inner| inner.strip_suffix(')'))
        .unwrap_or(value);
    name.strip_prefix("--").is_some_and(reads_as_words)
}

/// The marks a writer leaves where a value is not written (#3221), in capitals only. Any other
/// word (`changeme`, `example`) may be a weak password, so it is not one of them.
const PLACEHOLDERS: [&str; 2] = ["UNVERIFIED", "REDACTED"];

/// Whether `value`, with nothing round it, is a form no real value has: a mark of
/// [`PLACEHOLDERS`]; `<…>` with words inside; a mask of three or more of one of `*`, `•`, `.`,
/// `…` or `x`; or a variable in capitals (`$NAME`, `${NAME}`).
fn is_a_placeholder(value: &str) -> bool {
    if PLACEHOLDERS.contains(&value) {
        return true;
    }
    if let Some(inner) = value.strip_prefix('<').and_then(|v| v.strip_suffix('>')) {
        return !inner.is_empty()
            && inner.len() <= VARIABLE_NAME_MAX
            && inner
                .split([' ', '-', '_'])
                .all(|word| word == "…" || reads_as_a_word(word));
    }
    if let Some(first) = value.chars().next()
        && matches!(first, '*' | '•' | '.' | '…' | 'x' | 'X')
        && value.chars().all(|c| c == first)
        && value.chars().count() >= 3
    {
        return true;
    }
    value
        .strip_prefix("${")
        .and_then(|inner| inner.strip_suffix('}'))
        .or_else(|| value.strip_prefix('$'))
        .is_some_and(|name| {
            (2..=VARIABLE_NAME_MAX).contains(&name.len())
                && name.bytes().next().is_some_and(|b| b.is_ascii_uppercase())
                && name
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
                && name.bytes().filter(u8::is_ascii_digit).count() <= CODE_WORD_DIGITS_MAX
                && !CREDENTIAL_PREFIXES
                    .iter()
                    .any(|prefix| name.starts_with(prefix))
        })
}

/// `value` without one pair of Markdown's emphasis, a code span's backticks or square brackets
/// round it.
fn unemphasised(value: &str) -> &str {
    for (open, close) in [
        ("**", "**"),
        ("__", "__"),
        ("*", "*"),
        ("_", "_"),
        ("`", "`"),
        ("[", "]"),
    ] {
        if let Some(inner) = value
            .strip_prefix(open)
            .and_then(|rest| rest.strip_suffix(close))
            && !inner.is_empty()
        {
            return inner;
        }
    }
    value
}

/// Whether any word of `text` reads as a value ([`looks_like_a_value`]).
fn any_reads_as_a_value(text: &str) -> bool {
    text.split(crate::memstore::is_python_space)
        .any(looks_like_a_value)
}

/// The most of a line read beside a value to say that nothing on it reads as one. What is past
/// it is still asked for an assignment of its own.
const BESIDE_MAX: usize = 512;

/// The marks that may close a value: a sentence's, a list's and a quote's.
const CLOSING: [char; 8] = [',', '.', ';', ':', ')', '}', '"', '\''];

/// How many bytes of the value at `at`, assigned to the keyword at `key`, are read and hold no
/// credential (ADR 0141), or `None` when they may:
///
/// - **after any key**, a placeholder ([`is_a_placeholder`]), alone, in one pair of quotes or
///   brackets, or in Markdown's emphasis (`**UNVERIFIED**`); and the backtick that closes a code
///   span the keyword is in (`` `token:` ``);
/// - **after `token` or `secret` only**, words ([`reads_as_words`]) and colours
///   ([`is_a_colour`]). A weak password is a word, so a `password` key stays strict, and an API
///   key's with it.
///
/// **What stands beside it on its line must not read as a value** ([`looks_like_a_value`]),
/// nor may anything be written straight after it but closing marks; after a `password`'s
/// placeholder no word may follow at all. The line is read on from its end, so it excuses no
/// assignment after it. Nor may a key that only says it holds a value, written next, hold one
/// that could be this key's ([`a_value_key_carries_one`]).
fn no_credential_len(text: &str, key: std::ops::Range<usize>, at: usize) -> Option<usize> {
    let value = head_of(&text[at..], BESIDE_MAX);
    let value = &value[..value.find('\n').unwrap_or(value.len())];
    if closes_a_code_span(text, key.start, at, value) {
        return Some(1);
    }
    let named = &text[key];
    let lenient = ["token", "secret"]
        .iter()
        .any(|word| named.eq_ignore_ascii_case(word));
    // A password may start with a `$`, so after its key a bare `$NAME` is a variable only where the
    // name is a credential's own ([`is_a_variable_name`]).
    let of_a_password = ["password", "passwd"]
        .iter()
        .any(|word| named.eq_ignore_ascii_case(word));
    let stands_for_one = |one: &str| {
        is_a_placeholder(one)
            && (!of_a_password
                || one
                    .strip_prefix('$')
                    .is_none_or(|name| name.starts_with('{') || is_a_variable_name(name)))
    };
    let passes = |one: &str| {
        stands_for_one(one)
            || stands_for_one(unemphasised(one))
            || (lenient && (reads_as_words(one) || is_a_colour(one)))
    };
    let first = value.chars().next()?;
    let quoted = matches!(first, '"' | '\'');
    let end = if quoted {
        let end = quoted_end(value, 0)?;
        passes(&value[1..end - 1]).then_some(end)?
    } else if first == '<' {
        let end = value.find('>')? + 1;
        passes(&value[..end]).then_some(end)?
    } else {
        let word = &value[..value
            .find(crate::memstore::is_python_space)
            .unwrap_or(value.len())];
        // As it is first: a mask is made of what closes a sentence, and a code span's backticks
        // are a pair before the last of them is the sentence's.
        let bare = word.trim_end_matches(CLOSING);
        let spanned = bare.trim_end_matches('`').trim_end_matches(CLOSING);
        [word, bare, spanned]
            .into_iter()
            .find(|one| passes(one))?
            .len()
    };
    let after = &value[end..];
    if a_value_key_carries_one(after, passes) {
        return None;
    }
    let closed = after.trim_start_matches(|c: char| CLOSING.contains(&c) || matches!(c, ']' | '`'));
    let marked = closed.len() < after.len();
    // A quoted value ends at its quote: a minified line goes straight on after a comma.
    // Beside a password's placeholder, what goes on may hold the password under any name. A date
    // is none.
    if quoted && after.starts_with([',', ';', ')', ']', '}']) {
        let beside = after
            .split(|c: char| {
                crate::memstore::is_python_space(c)
                    || matches!(
                        c,
                        '"' | '\'' | ',' | ':' | ';' | '{' | '}' | '[' | ']' | '(' | ')'
                    )
            })
            .any(|word| looks_like_a_value(word) && !is_a_date(word));
        return (lenient || !beside).then_some(end);
    }
    let spaced = closed
        .chars()
        .next()
        .is_none_or(crate::memstore::is_python_space);
    let next = closed.trim_start();
    let joined = next.starts_with(['+', '.', '&', '|', '?', '=', ':'])
        || next.strip_prefix("or").is_some_and(|rest| {
            rest.trim_start_matches([' ', '\t'])
                .starts_with(['"', '\'', '`'])
        });
    let worded = !lenient && !marked && next.starts_with(char::is_alphanumeric);
    (spaced && !joined && !worded && !any_reads_as_a_value(next)).then_some(end)
}

/// Whether `word` is a day, or a day and what a split at `:` leaves of its time:
/// `2026-12-28T10`.
fn is_a_date(word: &str) -> bool {
    static ONCE: OnceLock<Regex> = OnceLock::new();
    ONCE.get_or_init(|| {
        Regex::new(
            r"\A(?:19|20)\d\d-?(?:0[1-9]|1[0-2])-?(?:0[1-9]|[12]\d|3[01])(?:[Tt](?:[01]\d|2[0-3])(?:[0-5]\d){0,2}(?:\.\d{1,9})?[Zz]?)?\z",
        )
        .expect("a pattern this module wrote")
    })
    .is_match(word)
}

/// A key that says only that it holds a value, next on the line: its name, in quotes or not, and
/// its separator.
fn value_key() -> &'static Regex {
    static ONCE: OnceLock<Regex> = OnceLock::new();
    ONCE.get_or_init(|| {
        Regex::new(&format!(
            "(?i)\\A(?:{BLANK}|[,;])*[\"'`]?(?:value|val|data|content|text)[\"'`]?{BLANK}*[:=]{BLANK}*"
        ))
        .expect("a pattern this module wrote")
    })
}

/// Whether the next key in `after`, what follows a value that is no credential, only says that it
/// holds a value ([`value_key`]) and holds one that could be the first key's:
/// `token: "none", value: "…"`. Each such key in a row is asked. What `passes` after the first
/// key passes here, and so do a value under six characters, a name, code, a reference and prose.
fn a_value_key_carries_one(after: &str, passes: impl Fn(&str) -> bool) -> bool {
    let mut rest = after;
    while let Some(key) = value_key().find(rest) {
        let value = &rest[key.end()..];
        let quoted = value.starts_with(['"', '\'']);
        let (one, end) = if quoted {
            // One that does not close within what is read is asked as far as it is read.
            quoted_end(value, 0).map_or((&value[1..], value.len()), |end| (&value[1..end - 1], end))
        } else {
            let end = value
                .find(|c: char| {
                    crate::memstore::is_python_space(c) || matches!(c, ',' | ';' | ')' | ']' | '}')
                })
                .unwrap_or(value.len());
            (&value[..end], end)
        };
        let prose = one.contains(crate::memstore::is_python_space);
        let harmless = one.chars().count() < 6
            || passes(one)
            || variable_name_len(one).is_some()
            || (!quoted && code_expression_len(one).is_some())
            || names_where_a_credential_lives(one);
        // Code goes unquoted in more shapes than are read as code, so there only a value that
        // reads as one counts.
        if !harmless && (any_reads_as_a_value(one) || (quoted && !prose)) {
            return true;
        }
        rest = &value[end..];
    }
    false
}

/// Whether `value`, at `at`, is the backtick that closes a code span the keyword at `key` is in,
/// straight after the `:` or `=` (`` `token:` ``), with a blank or a mark after it and nothing on
/// its line that reads as a value.
fn closes_a_code_span(text: &str, key: usize, at: usize, value: &str) -> bool {
    let Some(rest) = value.strip_prefix('`') else {
        return false;
    };
    let mut from = key.saturating_sub(BESIDE_MAX);
    while !text.is_char_boundary(from) {
        from += 1;
    }
    let before = &text[from..key];
    let before = &before[before.rfind('\n').map_or(0, |n| n + 1)..];
    before.matches('`').count() % 2 == 1
        && text[..at].ends_with([':', '='])
        && rest
            .chars()
            .next()
            .is_none_or(|c| crate::memstore::is_python_space(c) || "/,.;:)]|".contains(c))
        && !any_reads_as_a_value(rest)
}

/// How sure a finding is (ADR 0141): what decides how loudly it is said and what purlis's own
/// tools refuse, never whether a save holds its file back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Certainty {
    /// A keyword and a value: a credential, or a word that stands where one would.
    Guess,
    /// A key's own format: an issuer's prefix, an AWS key, a signed token, a private key with
    /// its material.
    Definite,
}

impl Certainty {
    fn of(rule: Rule) -> Self {
        if rule == Rule::Assignment {
            Self::Guess
        } else {
            Self::Definite
        }
    }

    /// The word a journal and a window's data say it with.
    pub fn word(self) -> &'static str {
        match self {
            Self::Guess => "guess",
            Self::Definite => "definite",
        }
    }
}

/// One credential a text holds, of every one it holds ([`sightings`]). Never its value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sighting {
    /// The rule's stable id, what an allowlist entry names.
    pub rule: &'static str,
    /// The kind, in the words [`found`] names it with.
    pub kind: &'static str,
    pub certainty: Certainty,
    /// The 1-based line it starts on, or `None` for one read only through the text's escapes.
    pub line: Option<usize>,
    /// What it matched, with the value hidden ([`found_and_shown`]), beside its line.
    pub shown: Option<String>,
    /// The value's fingerprint, as an allowlist entry names it ([`crate::scanallow`]).
    ///
    /// An assignment's value is what its quotes hold, or the rest of its line; a private key's is
    /// its material, however its lines are broken, so an entry for one key is never one for the
    /// next key in its file.
    pub fingerprint: String,
    /// Whether the value looks random, as real keys do ([`looks_random`]): the window asks once
    /// more before a guess like that is saved as *Not a secret* (ADR 0141).
    pub random: bool,
}

/// The fewest letters and digits together that can look random.
const RANDOM_MIN: usize = 16;

/// The fewest that can where they change places all through a value ([`mixes_throughout`]).
const MIXED_MIN: usize = 10;

/// Whether `value` looks random, as real keys do: a run of [`RANDOM_MIN`] letters and digits or
/// more that holds a letter and two digits, or whose letters change case four times or more, or
/// a value that [`mixes_throughout`]. Words joined by
/// hyphens, a sentence and a plain number are not.
fn looks_random(value: &str) -> bool {
    value
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|run| run.len() >= RANDOM_MIN)
        .any(|run| {
            let bytes = run.as_bytes();
            let digits = bytes.iter().filter(|b| b.is_ascii_digit()).count();
            let turns = bytes
                .windows(2)
                .filter(|two| {
                    two.iter().all(u8::is_ascii_alphabetic)
                        && two[0].is_ascii_uppercase() != two[1].is_ascii_uppercase()
                })
                .count();
            (digits >= 2 && digits < bytes.len()) || turns >= 4
        })
        || mixes_throughout(value)
}

/// Whether letters of either case and digits change places all through `value`, whatever stands
/// between them: a UUID, or a made password with symbols in it, which no single run of letters
/// and digits says. Words with a number at their end change places too seldom.
fn mixes_throughout(value: &str) -> bool {
    let kinds: Vec<u8> = value
        .bytes()
        .filter_map(|b| match b {
            b'0'..=b'9' => Some(0),
            b'a'..=b'z' => Some(1),
            b'A'..=b'Z' => Some(2),
            _ => None,
        })
        .collect();
    let changes = kinds.windows(2).filter(|two| two[0] != two[1]).count();
    kinds.len() >= MIXED_MIN && kinds.contains(&0) && changes * 3 >= kinds.len()
}

#[cfg(test)]
mod looks_random_tests {
    use super::looks_random;

    #[test]
    fn a_long_mix_looks_random_and_words_and_numbers_do_not() {
        // Joined here, so no scan of this repo reads one as a credential.
        for random in [
            ["9f86d081884c", "7d659a2feaa0"].concat(),
            ["qWeRtYuIoP", "aSdFgHjK"].concat(),
            ["x-", "k1m7qz9x2f", "4b8c3d5e"].concat(),
            ["3f2a91c4-7b1e-", "4d02-9a6c-5e8f1b7d2c30"].concat(),
            ["tR7#vq", "2!Lm9$xK"].concat(),
        ] {
            assert!(looks_random(&random), "{random}");
        }
        for plain in [
            "correct-horse-battery-staple",
            "changeme",
            "12345678901234567890",
            "yourplaceholderhere",
            "color.background.primary",
            "Password2024",
            "my-service-prod-2024",
            "2026-12-28",
        ] {
            assert!(!looks_random(plain), "{plain}");
        }
    }
}

/// **Every credential `text` holds**, as written and then as it reads through its escapes, for a
/// caller that judges each one: an allowed value never answers for another in the same file.
///
/// It asks [`found_as_read`]'s rules, and the vendors' own formats a push asks too
/// ([`vendor_hits`]); the first is the one that names. A value the text shows as written is not named again for an escape.
pub fn sightings(form: Option<Structured>, text: &str) -> Vec<Sighting> {
    let mut out: Vec<Sighting> = Vec::new();
    let mut seen: std::collections::HashSet<(&'static str, String)> =
        std::collections::HashSet::new();
    // Counted on from the last hit where the next is after it, so a file of many is read once.
    let (mut at, mut line) = (0, 1);
    for one in every_hit(text) {
        if one.hit.span.start < at {
            (at, line) = (0, 1);
        }
        line += text.as_bytes()[at..one.hit.span.start]
            .iter()
            .filter(|b| **b == b'\n')
            .count();
        at = one.hit.span.start;
        seen.insert((one.rule, one.value.clone()));
        out.push(Sighting {
            rule: one.rule,
            kind: one.hit.label,
            certainty: one.certainty,
            line: Some(line),
            shown: Some(shown_of(text, &one.hit)),
            fingerprint: crate::scanallow::fingerprint(&one.value),
            random: looks_random(&one.value),
        });
    }
    let mut read_as = |hits: Vec<EveryHit>| {
        for one in hits {
            if seen.insert((one.rule, one.value.clone())) {
                out.push(Sighting {
                    rule: one.rule,
                    kind: one.hit.label,
                    certainty: one.certainty,
                    line: None,
                    shown: None,
                    fingerprint: crate::scanallow::fingerprint(&one.value),
                    random: looks_random(&one.value),
                });
            }
        }
    };
    for read in form
        .map(|form| parsed_texts(form, text))
        .unwrap_or_default()
    {
        read_as(every_hit(&read));
    }
    for read in readings(text) {
        read_as(every_hit(&read));
    }
    for read in joined_readings(text) {
        read_as(every_joined_hit(&read));
    }
    for read in web_readings(text) {
        read_as(every_hit(&read));
    }
    out
}

/// One of [`every_hit`]: the hit, its rule, and the value a fingerprint names.
struct EveryHit {
    rule: &'static str,
    certainty: Certainty,
    hit: Hit,
    value: String,
}

/// Every hit of [`secret_at`]'s rules and then [`token_at`]'s in `text`, by rule in their order
/// and, within one, along the text: the first is the one [`found`] names.
fn every_hit(text: &str) -> Vec<EveryHit> {
    let mut out = keys_hit(text, |out| {
        out.extend(assignments_in(text, Reach::Refused).map(|one| EveryHit {
            rule: Rule::Assignment.id(),
            certainty: Certainty::Guess,
            value: assigned_value(&text[one.value..one.span.end]),
            hit: Hit {
                label: ASSIGNMENT_LABEL,
                span: one.span,
                key: Some(one.key),
            },
        }));
    });
    out.extend(tokens_in(text).map(|span| EveryHit {
        rule: FORGE_TOKEN.0,
        certainty: Certainty::Definite,
        value: text[span.clone()].to_owned(),
        hit: Hit {
            label: FORGE_TOKEN.1,
            span,
            key: None,
        },
    }));
    vendor_hits(text, &mut out);
    out
}

/// Adds to `out` each vendor shape ([`GITLEAKS`]) in `text` that no key's own rule names already:
/// a save holds back whatever its own push would refuse (ADR 0141). A line is asked only the rules
/// whose marker it holds ([`vendor_keywords`]).
fn vendor_hits(text: &str, out: &mut Vec<EveryHit>) {
    let (keywords, rule_of) = vendor_keywords();
    if !keywords.is_match(text) {
        return;
    }
    let known = out.len();
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        let mut rules: Vec<usize> = keywords
            .matches(line)
            .iter()
            .map(|keyword| rule_of[keyword])
            .collect();
        rules.sort_unstable();
        rules.dedup();
        for rule in rules {
            let (id, label, rx) = &gitleaks()[rule];
            for caps in rx.captures_iter(line) {
                let hit = the_finding(&caps);
                let span = start + hit.start()..start + hit.end();
                let named = out[..known].iter().any(|one| {
                    one.rule != Rule::Assignment.id()
                        && one.hit.span.start < span.end
                        && span.start < one.hit.span.end
                });
                if !named {
                    out.push(EveryHit {
                        rule: id,
                        certainty: Certainty::Definite,
                        value: text[span.clone()].to_owned(),
                        hit: Hit {
                            label,
                            span,
                            key: None,
                        },
                    });
                }
            }
        }
        start += line.len();
    }
}

/// [`every_hit`] of a reading that joins lines, as [`joined_kind`] reads one: an assignment only
/// where a `"""` string opens its value.
fn every_joined_hit(read: &str) -> Vec<EveryHit> {
    let mut out = keys_hit(read, |out| {
        out.extend(opened_assignments(read).into_iter().map(|value| {
            let line = &read[value.clone()];
            EveryHit {
                rule: Rule::Assignment.id(),
                certainty: Certainty::Guess,
                value: assigned_value(line),
                hit: Hit {
                    label: ASSIGNMENT_LABEL,
                    span: value,
                    key: None,
                },
            }
        }));
    });
    out.extend(tokens_in(read).map(|span| EveryHit {
        rule: FORGE_TOKEN.0,
        certainty: Certainty::Definite,
        value: read[span.clone()].to_owned(),
        hit: Hit {
            label: FORGE_TOKEN.1,
            span,
            key: None,
        },
    }));
    vendor_hits(read, &mut out);
    out
}

/// The hits in `text` of each rule of [`checks`], with `assignments` adding the
/// credential-assignment rule's where it stands among them.
fn keys_hit(text: &str, assignments: impl Fn(&mut Vec<EveryHit>)) -> Vec<EveryHit> {
    let mut out = Vec::new();
    for &(rule, label, ref rx, _) in compiled() {
        if rule == Rule::Assignment {
            assignments(&mut out);
            continue;
        }
        out.extend(shapes_in(rule, rx, text).map(|span| EveryHit {
            rule: rule.id(),
            certainty: Certainty::of(rule),
            value: if rule == Rule::PrivateKey {
                key_material(&text[span.start..])
            } else {
                text[span.clone()].to_owned()
            },
            hit: Hit {
                label,
                span,
                key: None,
            },
        }));
    }
    out
}

/// The most of a private key read for its fingerprint: a 16,384-bit RSA key is under 13 KiB.
const KEY_MAX: usize = 16 << 10;

/// The private key that starts `text` with its header, up to the next PEM mark, or to
/// [`KEY_MAX`] where there is none.
fn key_body(text: &str) -> &str {
    const OPENS: &str = "-----BEGIN";
    let near = head_of(text, KEY_MAX);
    // Its own header starts it, so the next mark is looked for past that one's opening.
    let own = if near.starts_with(OPENS) {
        OPENS.len()
    } else {
        0
    };
    &near[..own + before_the_next_mark(&near[own..]).len()]
}

/// The private key that starts `text` with its header, as its fingerprint names it: its base64
/// alone, up to its `END` line, so the same key reads the same with its lines broken, indented
/// or written as `\n`.
fn key_material(text: &str) -> String {
    key_body(text)
        .replace("\\n", "")
        .replace("\\r", "")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '='))
        .collect()
}

/// The most of an unquoted value its fingerprint reads. A credential further along the line is a
/// finding of its own.
const ASSIGNED_MAX: usize = 1024;

/// The value a line assigns, from where it starts, as its fingerprint names it: what a pair of
/// quotes holds when the assignment ends there, else the rest of the line.
fn assigned_value(line: &str) -> String {
    if line.starts_with(['"', '\''])
        && let Some(end) = quoted_end(line, 0)
        && end > 2
    {
        let after = line[end..].trim_start_matches([' ', '\t']);
        if after.is_empty() || after.starts_with([',', ';', ')', ']', '}', '\r']) {
            return line[1..end - 1].to_owned();
        }
    }
    crate::memstore::py_rstrip(head_of(line, ASSIGNED_MAX)).to_owned()
}

/// What a rule matched: its label, where, and for a credential assignment its keyword, which
/// is all of the match a caller may show.
struct Hit {
    label: &'static str,
    span: std::ops::Range<usize>,
    key: Option<std::ops::Range<usize>>,
}

/// The KIND of secret `text` appears to hold, or `None`.
///
/// Every match of a rule that carries a value is asked whether that value merely NAMES where a
/// credential lives, so one exempt assignment does not excuse the next one on the line below.
/// A bare token behind one of [`CREDENTIAL_PREFIXES`] is asked last, so every guard built on
/// this answer — a settings save, a written memory, a session record, a handoff brief — refuses
/// the same tokens [`found`] does, and every kind the Python rules named stays the one named.
pub fn secret_kind(text: &str) -> Option<&'static str> {
    secret_at(text)
        .or_else(|| token_at(text))
        .map(|hit| hit.label)
}

/// [`secret_kind`], with where the match that decided it is — the one walk both answer from,
/// so the kind and where it is can never disagree.
fn secret_at(text: &str) -> Option<Hit> {
    for &(rule, label, ref rx, _) in compiled() {
        let hit = match rule {
            Rule::Assignment => assignment_at(text).map(|(span, key)| Hit {
                label,
                span,
                key: Some(key),
            }),
            // A rule with no value to ask about hits at its first match that holds its key.
            _ => shapes_in(rule, rx, text).next().map(|span| Hit {
                label,
                span,
                key: None,
            }),
        };
        if hit.is_some() {
            return hit;
        }
    }
    None
}

/// The first credential assignment in `text` that is one: where it is, to the end of its line,
/// and where its keyword is.
///
/// `finditer`'s own walk, written out, because a position has to be REJECTED and resumed from:
///
/// - a match whose leading word boundary is `regex`'s and not CPython's is not a match at all,
///   and Python's search carries on from the next character — not from the end of the text this
///   engine happened to consume. Resuming at the end instead would step over a real assignment
///   later on the same line, which is the same defect the folded lookahead above exists to
///   avoid;
/// - a value that is a variable's name ([`variable_name_len`]) or a code expression
///   ([`code_expression_len`]) is stepped over, and the line is read on from the end of it, so
///   an assignment after it is still asked;
/// - a value that is a placeholder, Markdown's punctuation or, after a `token` or `secret` key,
///   words ([`no_credential_len`]) is stepped over the same way;
/// - a value that names where a credential lives ([`names_where_a_credential_lives`]) is the
///   whole rest of its line, and the walk carries on from there.
///
/// Walked with [`assignment_head`], so stepping on never reads a line's tail twice.
fn assignment_at(text: &str) -> Option<(std::ops::Range<usize>, std::ops::Range<usize>)> {
    assignments_in(text, Reach::Refused)
        .next()
        .map(|one| (one.span, one.key))
}

/// One credential assignment: where it is, to the end of its line, its keyword, and where its
/// value starts.
struct Assignment {
    span: std::ops::Range<usize>,
    key: std::ops::Range<usize>,
    value: usize,
}

/// Each credential assignment of `text`, in order ([`assignment_at`] is the first). After one,
/// the walk goes on from the character after its value's first, so an assignment inside the rest
/// of its line is one of its own.
fn assignments_in(text: &str, reach: Reach) -> impl Iterator<Item = Assignment> + '_ {
    let mut at = 0;
    // The end of the last line read, so a line of many assignments is measured once.
    let mut line_end = 0;
    std::iter::from_fn(move || {
        let one = next_assignment(text, at, reach, &mut line_end)?;
        at = after_one_char(text, one.value);
        Some(one)
    })
}

/// The first assignment of `text` at or after `at`.
fn next_assignment(
    text: &str,
    mut at: usize,
    reach: Reach,
    known_end: &mut usize,
) -> Option<Assignment> {
    let head = assignment_head();
    while at <= text.len() {
        let caps = head.captures_at(text, at)?;
        let whole = caps.get(0).expect("group 0 is always set on a match");
        if !python_boundary_before(text, whole.start()) {
            at = after_one_char(text, whole.start());
            continue;
        }
        let value = caps.name("value").expect("the rule has a value group");
        if caps.name("next").is_some() {
            // The separator ended its line, so the value is the next line's: only a lone word
            // that reads as a value (`Password:` over a secret, a YAML key over a scalar) is
            // one. Prose ending in `token:` over a command line is not (#7628).
            let end = text[value.start()..]
                .find('\n')
                .map_or(text.len(), |n| value.start() + n);
            let line = crate::memstore::py_rstrip(&text[value.start()..end]);
            let lone = !line.chars().any(crate::memstore::is_python_space);
            if !(lone && looks_like_a_value(line)) {
                at = after_one_char(text, whole.start());
                continue;
            }
        }
        let named = variable_name_len(&text[value.start()..])
            .or_else(|| code_expression_len(&text[value.start()..]));
        if let Some(named) = named {
            // A name or an expression is at least one character, so this always advances.
            at = value.start() + named;
            continue;
        }
        if let Some(placeholder) = curl_placeholder_len(text, value.start()) {
            // A placeholder is at least five characters, so this always advances.
            at = value.start() + placeholder;
            continue;
        }
        let key = caps.name("key").expect("the rule has a key group").range();
        if reach == Reach::Refused
            && let Some(named) = no_credential_len(text, key.clone(), value.start())
        {
            // At least one character, so this always advances.
            at = value.start() + named;
            continue;
        }
        if *known_end < value.start() {
            *known_end = text[value.start()..]
                .find('\n')
                .map_or(text.len(), |n| value.start() + n);
        }
        let line_end = *known_end;
        // `rstrip` before the reference test, as Python does: the value runs to the end of the
        // line and a reference does not include the spaces after it — and `rstrip` takes the
        // four separator controls `trim_end` leaves behind, which used to make a plain
        // `vault:forge/gh␜` read as a credential.
        if names_where_a_credential_lives(crate::memstore::py_rstrip(
            &text[value.start()..line_end],
        )) {
            // The value is at least six characters, so this always advances.
            at = line_end;
            continue;
        }
        return Some(Assignment {
            span: whole.start()..line_end,
            key,
            value: value.start(),
        });
    }
    None
}

/// How many bytes of the value at `at` are a curl placeholder, or `None` when it is not one
/// (#6962): `{{NAME}}`, with `NAME` a variable's name (`[A-Za-z_][A-Za-z0-9_]*`), holding the
/// field alone (the text, its line or the word ends after it, or a quote or `&` closes the
/// field), where an argument of `curl` on the same line, before any `#` comment, reads `NAME`
/// from somewhere that keeps its value off the line: `--variable %NAME` (the environment) or
/// `--variable NAME@…` (a file). curl fills it in from that variable, which is how the secrets
/// guide hands a vault's value to curl, so it holds a name and not a value. `--variable
/// NAME=…` and `--variable %NAME=…` put a value on the line, so they qualify nothing.
/// Any other `{{…}}` is read as a value.
///
/// A future policy key, `secrets.curl_placeholders` (default `true`), may turn this off (Q307).
fn curl_placeholder_len(text: &str, at: usize) -> Option<usize> {
    static PLACEHOLDER: OnceLock<Regex> = OnceLock::new();
    let placeholder = PLACEHOLDER.get_or_init(|| {
        Regex::new(r#"\A\{\{([A-Za-z_][A-Za-z0-9_]*)\}\}(?:\z|[\s'"&])"#)
            .expect("a pattern this module wrote")
    });
    let caps = placeholder.captures(&text[at..])?;
    let name = caps.get(1).expect("the pattern has a name group").as_str();
    let line_start = text[..at].rfind('\n').map_or(0, |n| n + 1);
    let line_end = text[at..].find('\n').map_or(text.len(), |n| at + n);
    let line = &text[line_start..line_end];
    // The line's words up to a `#` comment; a `--variable` counts only after a `curl` word.
    let words: Vec<&str> = line
        .split_whitespace()
        .take_while(|w| !w.starts_with('#'))
        .collect();
    let after_curl = words
        .iter()
        .position(|w| *w == "curl" || w.ends_with("/curl"))
        .map_or(&[][..], |at| &words[at + 1..]);
    let named = after_curl.windows(2).any(|pair| {
        let spec = pair[1].trim_matches(['\'', '"']);
        pair[0] == "--variable"
            && (spec.strip_prefix('%') == Some(name)
                || spec.strip_prefix(name).is_some_and(|f| f.starts_with('@')))
    });
    named.then_some(2 + name.len() + 2)
}

/// The KIND of credential `text` holds by a rule that code does not trip, or `None` — what a
/// workspace repo's save refuses (ADR 0051), where [`secret_kind`]'s credential-assignment rule
/// would refuse `password: String`.
///
/// Only shapes that are a credential and nothing else: a PEM private key block, an AWS access
/// key, an AgentMail key, and a token behind one of [`CREDENTIAL_PREFIXES`] with at least
/// sixteen token characters after it. A JWT is left out: test fixtures carry them by the
/// hundred, and a signed token is not a key to anything by itself.
pub fn token_kind(text: &str) -> Option<&'static str> {
    token_at(text).map(|hit| hit.label)
}

/// [`token_kind`], with where the match that decided it is.
fn token_at(text: &str) -> Option<Hit> {
    for &(rule, label, ref rx, _) in compiled() {
        if rule.is_a_key()
            && let Some(span) = shapes_in(rule, rx, text).next()
        {
            return Some(Hit {
                label,
                span,
                key: None,
            });
        }
    }
    tokens_in(text).next().map(|span| Hit {
        label: FORGE_TOKEN.1,
        span,
        key: None,
    })
}

/// A form of document a file can be read in as well as scanned as text, known by its name.
///
/// JSON and TOML let a string spell any character as an escape (`\u0041` is `A`), so what the
/// file holds — what charter reads, and what anyone reading the file gets — is not always what
/// its bytes spell. [`parsed_kind`] asks the document as it reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Structured {
    Json,
    Toml,
}

impl Structured {
    /// The form `path` is read in by its extension (`.json`, `.toml`, any case), or `None`.
    /// Only the name is asked, so a file of any other name is never parsed.
    pub fn of(path: &str) -> Option<Self> {
        let ext = std::path::Path::new(path).extension()?.to_str()?;
        if ext.eq_ignore_ascii_case("json") {
            Some(Self::Json)
        } else if ext.eq_ignore_ascii_case("toml") {
            Some(Self::Toml)
        } else {
            None
        }
    }
}

/// [`secret_kind`] of `text` as the document reads, keys included: parsed as `form`, then
/// written out again with every escape decoded — JSON the way charter writes a manifest
/// ([`crate::pyjson::dumps_indent2_unicode`]), TOML by the `toml` writer — and then each key
/// and string value on its own. `None` for a document with no secret, and for text that does
/// not parse as `form`, whose bytes are all a scan of the text has to go on.
///
/// Asked through [`decoded_kind`], by the project save of each staged file of that form (#1295)
/// and by the settings editors of what is typed into them (#1304), so the two refuse the same
/// documents.
pub fn parsed_kind(form: Structured, text: &str) -> Option<&'static str> {
    parsed_texts(form, text)
        .iter()
        .find_map(|one| secret_kind(one))
}

/// The document as written out again, then each of its strings on its own (D-1295-6), or
/// nothing for a text that does not parse as `form`. The whole document first, so a key and its value still read as an
/// assignment; then each string, where an escaped control character is the character it
/// spells — the writers keep `\n` and `\t` as two characters, and the letter after the
/// backslash would otherwise hide the start of what follows it.
fn parsed_texts(form: Structured, text: &str) -> Vec<String> {
    let mut strings = Vec::new();
    let whole = match form {
        Structured::Json => {
            let Ok(doc) = serde_json::from_str(text) else {
                return Vec::new();
            };
            json_strings(&doc, &mut strings);
            let whole = crate::pyjson::dumps_indent2_unicode(&doc);
            return owned(whole, &strings);
        }
        Structured::Toml => {
            let Ok(table) = text.parse::<toml::Table>() else {
                return Vec::new();
            };
            toml_strings(&table, &mut strings);
            toml::to_string(&table).map(|whole| owned(whole, &strings))
        }
    };
    whole.unwrap_or_default()
}

/// `whole`, then each of `strings`.
fn owned(whole: String, strings: &[&str]) -> Vec<String> {
    std::iter::once(whole)
        .chain(strings.iter().map(|one| (*one).to_owned()))
        .collect()
}

/// Every key and string value of a JSON document, in document order.
fn json_strings<'a>(value: &'a serde_json::Value, out: &mut Vec<&'a str>) {
    match value {
        serde_json::Value::String(s) => out.push(s),
        serde_json::Value::Array(items) => items.iter().for_each(|item| json_strings(item, out)),
        serde_json::Value::Object(map) => map.iter().for_each(|(key, item)| {
            out.push(key);
            json_strings(item, out);
        }),
        _ => {}
    }
}

/// Every key and string value of a TOML table, in document order.
fn toml_strings<'a>(table: &'a toml::Table, out: &mut Vec<&'a str>) {
    fn value<'a>(item: &'a toml::Value, out: &mut Vec<&'a str>) {
        match item {
            toml::Value::String(s) => out.push(s),
            toml::Value::Array(items) => items.iter().for_each(|one| value(one, out)),
            toml::Value::Table(table) => toml_strings(table, out),
            _ => {}
        }
    }
    for (key, item) in table {
        out.push(key);
        value(item, out);
    }
}

/// [`secret_kind`] of `text` as written, then as it reads ([`decoded_kind`]). What the settings
/// editors refuse a typed document for, and — with the line [`found`] gives as written — what
/// a project save refuses a staged file for, so the two can never disagree (#1304).
pub fn kind_as_read(form: Option<Structured>, text: &str) -> Option<&'static str> {
    secret_kind(text).or_else(|| decoded_kind(form, text))
}

/// [`secret_kind`] of what `text` spells through its escapes, for a caller that has asked the
/// text as written already: the parsed document when `form` names one and the text parses
/// ([`parsed_kind`]), then each reading of the text with its escapes decoded and no parse
/// ([`readings`]).
///
/// The parse reads a quoted key as the bare key it is, so a key and its value still form an
/// assignment; the lexical pass reads what the parse refuses or drops — comments, a trailing
/// comma, JSON5, JSON lines, a key given twice — and a file of any name (#1304).
///
/// A reading that joins a line ending in a backslash to the next ([`joined_line_at`]) is asked
/// [`joined_kind`]: every rule but the credential-assignment rule as it is, and that one only
/// where a `"""` string opens the value (D-1315-6, #1346). A Markdown hard line break
/// (`token:\` and a word on the next line) is prose, and an assignment whose value starts
/// before the break is read as written already.
pub fn decoded_kind(form: Option<Structured>, text: &str) -> Option<&'static str> {
    form.and_then(|form| parsed_kind(form, text))
        .or_else(|| readings(text).iter().find_map(|read| secret_kind(read)))
        .or_else(|| {
            joined_readings(text)
                .iter()
                .find_map(|read| joined_kind(read))
        })
        .or_else(|| web_readings(text).iter().find_map(|read| secret_kind(read)))
}

/// [`secret_kind`] of a reading whose lines ending in a backslash were joined to the next: each
/// rule in [`checks`]'s order, the credential-assignment rule only where its value starts after
/// a TOML-like `= """` opener ([`opened_assignments`]), then the bare token rule (#1346).
///
/// The join is TOML's, and only a basic `"""` string reads a line-ending backslash as one, so an
/// assignment the join completes is one whose `"""` string the join is inside of. A value
/// after `:` or a bare `=` is a Markdown hard break or prose (D-1315-6), and stays unread here.
fn joined_kind(read: &str) -> Option<&'static str> {
    for &(rule, label, ref rx, _) in compiled() {
        let hit = match rule {
            Rule::Assignment => !opened_assignments(read).is_empty(),
            _ => shapes_in(rule, rx, read).next().is_some(),
        };
        if hit {
            return Some(label);
        }
    }
    token_at(read).map(|hit| hit.label)
}

/// Each credential assignment of `read`, as [`secret_at`] reads one, whose value is a `"""`
/// string: where its value is, to the end of its line. A keyword, `=` and `"""`, with the
/// assignment rule's own boundary in front and its own exemption for a value that names where a
/// credential lives.
fn opened_assignments(read: &str) -> Vec<std::ops::Range<usize>> {
    static ONCE: OnceLock<Regex> = OnceLock::new();
    let opener = ONCE.get_or_init(|| {
        Regex::new(
            &[
                r"(?i)(?:password|passwd|ap".to_owned(),
                format!("{I_CLASS}[_-]?key|ap{I_CLASS}key"),
                r"|secret|token)\b".to_owned(),
                format!("{BLANK}*={BLANK}*\"\"\""),
            ]
            .concat(),
        )
        .expect("a pattern this module wrote")
    });
    let mut out = Vec::new();
    let (mut at, mut line_end) = (0, 0);
    while at <= read.len() {
        let Some(open) = opener.find_at(read, at) else {
            break;
        };
        at = after_one_char(read, open.start());
        if !python_boundary_before(read, open.start()) {
            continue;
        }
        // The assignment rule itself, from the keyword: the opener is its separator, so it
        // matches here or nowhere, and its value is read as it would be on one line.
        let Some(caps) = assignment_head().captures_at(read, open.start()) else {
            continue;
        };
        let whole = caps.get(0).expect("group 0 is always set on a match");
        if whole.start() != open.start() {
            continue;
        }
        let value = caps
            .name("value")
            .expect("the rule has a value group")
            .start();
        if line_end < value {
            line_end = read[value..].find('\n').map_or(read.len(), |n| value + n);
        }
        if !names_where_a_credential_lives(crate::memstore::py_rstrip(&read[value..line_end])) {
            out.push(value..line_end);
        }
    }
    out
}

/// [`found`] in `text` as written — its kind, and the line it starts on — then
/// [`decoded_kind`] of what it spells, with no line, since the decoded text's lines are not the
/// text's. What a project save refuses a staged file for, and what every guard that names a
/// line asks, so the first guard gives the answer the save gives last (#1315).
pub fn found_as_read(
    form: Option<Structured>,
    text: &str,
) -> Option<(Option<usize>, &'static str)> {
    if let Some(found) = found(text) {
        return Some((Some(found.line), found.kind));
    }
    decoded_kind(form, text).map(|kind| (None, kind))
}

/// The kind of credential `text` may hold, for a caller that hides it and refuses nothing: a log,
/// a report, a kept message. [`kind_as_read`], and what the same patterns match with none of the
/// words, placeholders, links and quoted headers it lets through, since hiding one costs
/// nothing ([`Reach::Masked`]).
pub fn kind_to_hide(text: &str) -> Option<&'static str> {
    kind_as_read(None, text)
        .or_else(|| wide_kind(text))
        .or_else(|| readings(text).iter().find_map(|read| wide_kind(read)))
        .or_else(|| {
            joined_readings(text).iter().find_map(|read| {
                // An assignment a join completes is read as [`joined_kind`] reads it.
                wide_key(read)
            })
        })
        .or_else(|| web_readings(text).iter().find_map(|read| wide_kind(read)))
}

/// The first of the patterns `text` matches, an assignment included ([`kind_to_hide`]).
fn wide_kind(text: &str) -> Option<&'static str> {
    wide_key(text).or_else(|| {
        assignments_in(text, Reach::Masked)
            .next()
            .map(|_| ASSIGNMENT_LABEL)
    })
}

/// The first of the patterns with a format of their own that `text` matches ([`kind_to_hide`]).
fn wide_key(text: &str) -> Option<&'static str> {
    compiled()
        .iter()
        .find(|(rule, _, rx, _)| *rule != Rule::Assignment && rx.is_match(text))
        .map(|(_, kind, _, _)| *kind)
        .or_else(|| prefixed_token().is_match(text).then_some(FORGE_TOKEN.1))
}

/// [`token_kind`] of `text` as written, then of each reading with its escapes decoded
/// ([`readings`]). What a workspace repo's save refuses a staged file for.
pub fn token_kind_as_read(text: &str) -> Option<&'static str> {
    token_kind(text).or_else(|| {
        readings(text)
            .iter()
            .chain(joined_readings(text).iter())
            .chain(web_readings(text).iter())
            .find_map(|read| token_kind(read))
    })
}

/// **Each reading of `text` through the encodings a web page spells characters in** (#5954):
/// its HTML character references decoded ([`entities_decoded`]), its percent-encoding decoded
/// ([`percent_decoded`]), each of those through the other, and every one of them through its
/// string escapes as well ([`readings`]). Nothing when `text` holds neither, so a text with no
/// `&` and no `%` is asked nothing more. Each reading is one linear pass.
///
/// What every guard that reads through escapes ([`decoded_kind`], [`token_kind_as_read`]) reads
/// through too, so an artifact's page cannot hide a token behind `&#x67;` or `%67`.
fn web_readings(text: &str) -> Vec<String> {
    let entities = entities_decoded(text);
    let percent = percent_decoded(text);
    let both = [
        entities.as_deref().and_then(percent_decoded),
        percent.as_deref().and_then(entities_decoded),
    ];
    let mut out: Vec<String> = Vec::new();
    for read in [entities, percent].into_iter().chain(both).flatten() {
        if out.contains(&read) {
            continue;
        }
        let escaped = readings(&read);
        out.push(read);
        out.extend(escaped);
    }
    out
}

/// `text` with its percent-encoding (`%HH`) decoded, as a URL's reader decodes it; `None` when
/// it holds none. Bytes that spell no UTF-8 read as U+FFFD.
fn percent_decoded(text: &str) -> Option<String> {
    if !text.contains('%') {
        return None;
    }
    match percent_encoding::percent_decode_str(text).decode_utf8_lossy() {
        std::borrow::Cow::Borrowed(_) => None,
        std::borrow::Cow::Owned(read) => Some(read),
    }
}

/// **The HTML named character references that spell an ASCII character**, and the character.
/// A credential is spelled in ASCII, and no letter or digit has a named reference, so these
/// are every name a token could hide behind; any other name stays as written. The four HTML
/// still reads without their `;` are listed bare too. A lexical read, not a parser's: a
/// parser refuses a page's bare `&` or unknown name, and this must read every page.
const NAMED: &[(&str, char)] = &[
    ("Tab;", '\t'),
    ("NewLine;", '\n'),
    ("excl;", '!'),
    ("quot;", '"'),
    ("QUOT;", '"'),
    ("num;", '#'),
    ("dollar;", '$'),
    ("percnt;", '%'),
    ("amp;", '&'),
    ("AMP;", '&'),
    ("apos;", '\''),
    ("lpar;", '('),
    ("rpar;", ')'),
    ("ast;", '*'),
    ("midast;", '*'),
    ("plus;", '+'),
    ("comma;", ','),
    ("period;", '.'),
    ("sol;", '/'),
    ("colon;", ':'),
    ("semi;", ';'),
    ("lt;", '<'),
    ("LT;", '<'),
    ("equals;", '='),
    ("gt;", '>'),
    ("GT;", '>'),
    ("quest;", '?'),
    ("commat;", '@'),
    ("lsqb;", '['),
    ("lbrack;", '['),
    ("bsol;", '\\'),
    ("rsqb;", ']'),
    ("rbrack;", ']'),
    ("Hat;", '^'),
    ("lowbar;", '_'),
    ("UnderBar;", '_'),
    ("grave;", '`'),
    ("DiacriticalGrave;", '`'),
    ("lcub;", '{'),
    ("lbrace;", '{'),
    ("verbar;", '|'),
    ("vert;", '|'),
    ("VerticalLine;", '|'),
    ("rcub;", '}'),
    ("rbrace;", '}'),
    ("amp", '&'),
    ("AMP", '&'),
    ("quot", '"'),
    ("QUOT", '"'),
    ("lt", '<'),
    ("LT", '<'),
    ("gt", '>'),
    ("GT", '>'),
];

/// The most digits a numeric character reference is read with: `&#x10FFFF;` has six hex
/// digits and `&#1114111;` seven decimal ones. Looking no further keeps each reference a
/// bounded look, so a text of `&#` and digits reads in one linear pass.
const REFERENCE_DIGITS: usize = 7;

/// `text` with its HTML character references decoded: numeric ones (`&#103;`, `&#x67;`, with
/// or without the `;`) and the [`NAMED`] ones. A reference that spells no character, and any
/// other `&`, stays as written. `None` when nothing was decoded.
fn entities_decoded(text: &str) -> Option<String> {
    if !text.contains('&') {
        return None;
    }
    let mut out = String::with_capacity(text.len());
    let mut changed = false;
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        match reference_at(after) {
            Some((ch, len)) => {
                out.push(ch);
                changed = true;
                rest = &after[len..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    changed.then_some(out)
}

/// The character the reference whose body starts `s` (the text after its `&`) spells, and how
/// many bytes of `s` it takes.
fn reference_at(s: &str) -> Option<(char, usize)> {
    if let Some(number) = s.strip_prefix('#') {
        let (radix, digits_at) = match number.as_bytes().first() {
            Some(b'x' | b'X') => (16, 2),
            _ => (10, 1),
        };
        let body = &s[digits_at..];
        let digits = body
            .bytes()
            .take(REFERENCE_DIGITS + 1)
            .take_while(|b| b.is_ascii_digit() || (radix == 16 && b.is_ascii_hexdigit()))
            .count();
        if digits == 0 || digits > REFERENCE_DIGITS {
            return None;
        }
        let ch = u32::from_str_radix(&body[..digits], radix)
            .ok()
            .and_then(char::from_u32)?;
        let semi = usize::from(body.as_bytes().get(digits) == Some(&b';'));
        return Some((ch, digits_at + digits + semi));
    }
    NAMED
        .iter()
        .find(|(name, _)| s.starts_with(name))
        .map(|(name, ch)| (*ch, name.len()))
}

/// How many times the escapes of a text are decoded, each time from the last reading: twice
/// reads JSON held inside a JSON string — a tool's result in a transcript — whose own escapes
/// are escaped once more (D-1304-10). Each round is one linear pass.
const ROUNDS: usize = 2;

/// Each reading of `text` with its escapes decoded and no line joined, up to [`ROUNDS`] deep,
/// stopping at the first that decodes nothing more.
fn readings(text: &str) -> Vec<String> {
    mapped_readings(text, false, Joins::Kept)
        .into_iter()
        .map(|(read, _)| read)
        .collect()
}

/// Each reading of `text` with its escapes decoded and every line that ends in a backslash
/// joined to the next ([`joined_line_at`]), where that reads otherwise than [`readings`]. Kept
/// apart, so a join only ever adds what is found: joining `abc\` to a token on the next line
/// makes one word of them, which the reading without the join still reads apart (#1315).
fn joined_readings(text: &str) -> Vec<String> {
    with_joins(text, false)
        .into_iter()
        .map(|(read, _)| read)
        .collect()
}

/// The readings of `text` with lines joined, mapped when `mapped`, that differ from those
/// without.
fn with_joins(text: &str, mapped: bool) -> Vec<(String, Vec<usize>)> {
    let apart = mapped_readings(text, false, Joins::Kept);
    mapped_readings(text, mapped, Joins::Made)
        .into_iter()
        .enumerate()
        .filter(|(at, (read, _))| apart.get(*at).is_none_or(|(other, _)| other != read))
        .map(|(_, reading)| reading)
        .collect()
}

/// Whether a reading joins a line that ends in a backslash to the next.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Joins {
    Kept,
    Made,
}

/// [`readings`] (or, with [`Joins::Made`], every reading with lines joined), each with — when
/// `mapped` — where each of its bytes sits in `text` (see [`decode`]).
fn mapped_readings(text: &str, mapped: bool, joins: Joins) -> Vec<(String, Vec<usize>)> {
    let mut out: Vec<(String, Vec<usize>)> = Vec::new();
    for _ in 0..ROUNDS {
        let last = out.last().map_or(text, |(read, _)| read.as_str());
        let mut map = Vec::new();
        let Some(read) = decode(last, mapped.then_some(&mut map), joins) else {
            break;
        };
        if let Some((_, before)) = out.last() {
            map = map.into_iter().map(|at| before[at]).collect();
        }
        out.push((read, map));
    }
    out
}

/// Each reading of `text` with its escapes decoded and no line joined, up to [`ROUNDS`] deep, with
/// where each of its bytes sits in `text` and, last, `text`'s length (see [`decode`]): for a caller
/// that looks in it for something other than a shape.
pub(crate) fn escapes_read(text: &str) -> Vec<(String, Vec<usize>)> {
    mapped_readings(text, true, Joins::Kept)
}

/// `text` with every string escape decoded to the character it spells, read lexically — no
/// parse, so it reads what a parser refuses, and one added line as well as a whole file. `None`
/// when `text` holds no escape, so a caller asks nothing twice. One round: [`readings`] goes
/// deeper.
///
/// The escapes of JSON and TOML (`\uXXXX` with surrogate pairs, `\UXXXXXXXX`, `\xHH`, `\n`,
/// `\t`, `\r`, `\b`, `\f`, `\e`, `\"`, `\/`, `\\`), the `\u{…}` of JavaScript and Rust,
/// and an octal escape. An escaped backslash is one backslash, so `\\u0041` reads as the six
/// characters it shows; a lone surrogate reads as U+FFFD. A backslash and a letter or digit
/// that spell no character this knows — YAML's `\v`, `\a`, `\N`, `\L`, a malformed `\u` —
/// read as one space (D-1304-9): whatever the character, it is not part of the word after it,
/// so a credential behind it starts a word. A backslash that ends its line joins that line to
/// the next, as in a TOML `"""` string ([`joined_line_at`]). Any other backslash stays as
/// written.
pub fn unescaped(text: &str) -> Option<String> {
    decode(text, None, Joins::Made)
}

/// [`unescaped`], with where each byte of the result came from: `map[i]` is the offset in
/// `text` of the escape (or character) that byte `i` was read from, and one more entry,
/// `text.len()`, closes the last.
fn decode(text: &str, mut map: Option<&mut Vec<usize>>, joins: Joins) -> Option<String> {
    if !text.contains('\\') {
        return None;
    }
    let mut out = String::with_capacity(text.len());
    let mut changed = false;
    let mut at = 0;
    while at < text.len() {
        if let Some(len) = (joins == Joins::Made)
            .then(|| joined_line_at(&text[at..]))
            .flatten()
        {
            changed = true;
            at += len;
            continue;
        }
        let (ch, len) = match escape_at(&text[at..]) {
            Some(read) => {
                changed = true;
                read
            }
            None => {
                let ch = text[at..].chars().next().expect("at is on a char boundary");
                (ch, ch.len_utf8())
            }
        };
        if let Some(map) = map.as_deref_mut() {
            map.extend(std::iter::repeat_n(at, ch.len_utf8()));
        }
        out.push(ch);
        at += len;
    }
    if let Some(map) = map {
        map.push(text.len());
    }
    changed.then_some(out)
}

/// How many bytes TOML's line-ending backslash at the start of `s` takes, when one is there:
/// the backslash, the blanks after it on its line, the line break, and every blank and line
/// break after that — all of which a `"""` string reads as nothing, joining its line to the
/// next (#1315). Each byte is looked at once more at most, so a text stays one linear pass.
fn joined_line_at(s: &str) -> Option<usize> {
    let rest = s.strip_prefix('\\')?;
    let blank = |b: &u8| *b == b' ' || *b == b'\t';
    let after_blanks = &rest[rest.bytes().take_while(blank).count()..];
    let after_break = after_blanks
        .strip_prefix('\n')
        .or_else(|| after_blanks.strip_prefix("\r\n"))?;
    let gap = after_break
        .bytes()
        .take_while(|b| blank(b) || *b == b'\n' || *b == b'\r')
        .count();
    Some(s.len() - after_break.len() + gap)
}

/// Whether `line`'s last character other than a blank is a backslash: one a TOML `"""` string
/// joins to the next line ([`joined_line_at`]). For a caller that reads a text a line at a
/// time and has to know which lines read as one.
pub fn joins_the_next_line(line: &str) -> bool {
    // The blanks [`joined_line_at`] passes over, then the `\r` of a `\r\n` break.
    let line = line.strip_suffix('\r').unwrap_or(line);
    line.trim_end_matches([' ', '\t']).ends_with('\\')
}

/// The longest `\u{…}` this reads: six hex digits and the closing brace. Looking no further
/// for the brace keeps each escape a bounded look, so a text of open `\u{` reads in one
/// linear pass.
const BRACED_MAX: usize = 7;

/// The character the escape at the start of `s` spells, and how many bytes it takes; `None`
/// when `s` does not start with one. A backslash and a letter or digit that spell nothing
/// known read as a space ([`unescaped`]). Every look is a few bytes ahead, never further.
fn escape_at(s: &str) -> Option<(char, usize)> {
    let rest = s.strip_prefix('\\')?;
    let first = *rest.as_bytes().first()?;
    spelled(rest).or_else(|| first.is_ascii_alphanumeric().then_some((' ', 2)))
}

/// What the escape whose body is `rest` (the text after its backslash) spells, when it spells
/// a character.
fn spelled(rest: &str) -> Option<(char, usize)> {
    let hex = |digits: &str| -> Option<u32> {
        (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| u32::from_str_radix(digits, 16).ok())
            .flatten()
    };
    let fixed = |n: usize| rest.get(1..=n).and_then(hex);
    match rest.as_bytes().first()? {
        b'n' => Some(('\n', 2)),
        b't' => Some(('\t', 2)),
        b'r' => Some(('\r', 2)),
        b'b' => Some(('\u{8}', 2)),
        b'f' => Some(('\u{c}', 2)),
        b'e' => Some(('\u{1b}', 2)),
        b'"' => Some(('"', 2)),
        b'/' => Some(('/', 2)),
        b'\\' => Some(('\\', 2)),
        b'0'..=b'7' => {
            let digits = rest
                .bytes()
                .take(3)
                .take_while(|b| (b'0'..=b'7').contains(b))
                .count();
            let value = u32::from_str_radix(&rest[..digits], 8).ok()?;
            Some((char::from_u32(value)?, 1 + digits))
        }
        b'x' => Some((char::from_u32(fixed(2)?)?, 4)),
        b'U' => Some((char::from_u32(fixed(8)?)?, 10)),
        b'u' if rest[1..].starts_with('{') => {
            let close = rest.as_bytes()[2..]
                .iter()
                .take(BRACED_MAX)
                .position(|b| *b == b'}')
                .filter(|n| (1..=6).contains(n))?;
            Some((char::from_u32(hex(&rest[2..2 + close])?)?, 4 + close))
        }
        b'u' => {
            let unit = fixed(4)?;
            if !(0xD800..0xE000).contains(&unit) {
                return Some((char::from_u32(unit)?, 6));
            }
            let low = rest
                .get(5..11)
                .and_then(|next| next.strip_prefix("\\u"))
                .and_then(hex)
                .filter(|low| (0xDC00..0xE000).contains(low));
            match low {
                Some(low) if unit < 0xDC00 => Some((
                    char::from_u32(0x10000 + ((unit - 0xD800) << 10) + (low - 0xDC00))?,
                    12,
                )),
                _ => Some(('\u{FFFD}', 6)),
            }
        }
        _ => None,
    }
}

/// What [`leaks`] finds on `line` only once its escapes are decoded ([`readings`], then
/// [`joined_readings`]): each with
/// the span of `line` it was read from — escapes and all, for a caller that names where it is —
/// and the value it spells, which is what a caller masks and fingerprints, so an allowlist
/// entry names a value however it is spelled. A hit whose rule and value the line as written,
/// or an earlier reading, already shows is that one, and is left to it; one that differs in
/// any character is its own, so a value read as written never answers for a longer one its
/// escapes spell.
pub fn escaped_leaks(line: &str) -> Vec<(Leak, String)> {
    escaped_leaks_beside(line, Reach::Refused, || leaks(line))
}

/// [`escaped_leaks`], given what [`leaks`] answers for `line` as written, which it asks only
/// when `line` holds an escape to read: without a backslash there is no reading but the line
/// itself, and nothing is found that the line as written does not already show.
fn escaped_leaks_beside(
    line: &str,
    reach: Reach,
    as_written: impl FnOnce() -> Vec<Leak>,
) -> Vec<(Leak, String)> {
    if !line.contains('\\') {
        return Vec::new();
    }
    // A set, so a line of many values is still read in one pass.
    let mut seen: std::collections::HashSet<(&'static str, String)> = as_written()
        .into_iter()
        .map(|leak| (leak.rule, value_of(line, &leak)))
        .collect();
    let mut out = Vec::new();
    let apart = mapped_readings(line, true, Joins::Kept);
    for (read, map) in apart.into_iter().chain(with_joins(line, true)) {
        for leak in kept(every_leak(&read, reach)) {
            let value = value_of(&read, &leak);
            if !seen.insert((leak.rule, value.clone())) {
                continue;
            }
            let span = map[leak.span.start]..map[leak.span.end];
            out.push((Leak { span, ..leak }, value));
        }
    }
    out
}

/// The value `leak` found in `text`, as its fingerprint names it: what it matched, or a private
/// key's material ([`key_material`]).
pub fn value_of(text: &str, leak: &Leak) -> String {
    if leak.rule == Rule::PrivateKey.id() {
        key_material(&text[leak.span.start..])
    } else {
        text[leak.span.clone()].to_owned()
    }
}

/// `value` of a finding of `rule`, [`masked`]: a private key by its header's words, since what
/// its fingerprint names is the key.
pub fn masked_value(rule: &str, value: &str) -> String {
    if rule == Rule::PrivateKey.id() {
        "-----BEGIN … PRIVATE KEY-----".to_owned()
    } else {
        masked(value)
    }
}

/// A credential [`found`] in a text: its kind, and the 1-based line it starts on. Never the
/// value, since every caller prints what it gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Found {
    pub kind: &'static str,
    pub line: usize,
}

/// The widest question this module answers: [`secret_kind`]'s rules, then [`token_kind`]'s
/// prefix rule for a bare token no assignment names. What a plane save refuses in any staged
/// file, and what a report redacts a line for.
pub fn found(text: &str) -> Option<Found> {
    found_and_shown(text).map(|(found, _)| found)
}

/// What stands for a value a caller must not show.
const HIDDEN: &str = "********";

/// [`found`], and what it matched as a window may show it, so the person can tell which of a
/// line's words the save read as a credential: for a credential assignment its keyword and
/// [`HIDDEN`] (`token = ********`), with nothing of the value and not its length; for any other
/// kind the match [`masked`], as a refused commit shows a key. Never the value.
pub fn found_and_shown(text: &str) -> Option<(Found, String)> {
    let hit = secret_at(text).or_else(|| token_at(text))?;
    let line = 1 + text.as_bytes()[..hit.span.start]
        .iter()
        .filter(|b| **b == b'\n')
        .count();
    let shown = shown_of(text, &hit);
    Some((
        Found {
            kind: hit.label,
            line,
        },
        shown,
    ))
}

/// What `hit` matched in `text`, with its value hidden ([`found_and_shown`]).
fn shown_of(text: &str, hit: &Hit) -> String {
    match &hit.key {
        Some(key) => format!("{} = {HIDDEN}", &text[key.clone()]),
        None => masked(&text[hit.span.clone()]),
    }
}

/// One thing a commit's added line would publish: its kind, and where on the line it is.
///
/// The span is for the caller to MASK ([`masked`]) and never to print as it is: every caller
/// shows what it gets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leak {
    /// The rule's stable id, what an allowlist entry names (`email`, `forge-token`, …).
    pub rule: &'static str,
    /// What it looks like, in words.
    pub kind: &'static str,
    pub span: std::ops::Range<usize>,
}

/// The forge-prefix rule, by its id and its words.
const FORGE_TOKEN: (&str, &str) = ("forge-token", "a token by its forge's prefix");

/// Whether `id` names a rule an allowlist entry can cover: one of [`leak_rules`], or one only a
/// project save asks (`credential-assignment`, `jwt`).
pub fn is_a_rule(id: &str) -> bool {
    leak_rules().iter().any(|(rule, _)| *rule == id)
        || checks().iter().any(|(rule, ..)| rule.id() == id)
}

/// Every rule [`leaks`] asks, by the id an allowlist entry names it with and the words a
/// refusal uses for it, in the order they are asked. `charter scan --explain` prints this.
///
/// Read from the rules' tables, never their compiled patterns: the project index asks this at
/// every chat start for its version, and compiling every pattern to name them cost each one
/// milliseconds (#5486).
pub fn leak_rules() -> Vec<(&'static str, &'static str)> {
    let keys = checks()
        .into_iter()
        .filter(|(rule, ..)| rule.is_a_key())
        .map(|(rule, kind, ..)| (rule.id(), kind));
    let vendors = GITLEAKS.iter().map(|(id, kind, ..)| (*id, *kind));
    let personal = pii_rules().into_iter().map(|(id, kind, ..)| (id, kind));
    keys.chain(std::iter::once(FORGE_TOKEN))
        .chain(vendors)
        .chain(personal)
        .collect()
}

/// Whether rule `id` finds personal data — a value a hash of it can be reversed from by
/// guessing, so an allowlist never names one by its fingerprint.
pub fn is_personal(id: &str) -> bool {
    pii().iter().any(|(rule, ..)| *rule == id)
}

/// Credential shapes from gitleaks' default rules that [`CREDENTIAL_PREFIXES`] and the PEM, AWS
/// and AgentMail rules do not already cover whole. Each is held by a vendor's own fixed marker — a
/// prefix, or a marker inside the token (Azure's `Q~`, Terraform's `.atlasv1.`, MaxMind's
/// `_mmk`) — so ordinary code does not match one; gitleaks' generic and entropy-only rules, and
/// its rules that read a vendor's NAME near an unmarked value, are left out for the reason
/// [`token_kind`] leaves the credential-assignment rule out (#773).
///
/// A rule with a capture group finds that group, so the characters it reads around a token to
/// know where it starts are not counted as the token. Where a pattern spells a whole literal a
/// token holds, one character is written as an escape, so the line that defines the rule is not
/// a line the rule refuses.
///
/// Each rule's last field is its keywords, as gitleaks' own rules carry them: the lower-case
/// literals one of which every token the rule matches holds, read in either case. A line that
/// holds none of them is not asked the rule's pattern ([`vendor_keywords`]), so a line costs one
/// pass for all the keywords and not one for each rule (#1800). A keyword is never narrower than
/// its pattern: each branch of an alternation has its own.
const GITLEAKS: [(&str, &str, &str, &[&str]); 63] = [
    (
        "slack-webhook",
        "Slack webhook",
        r"\bhooks\.slack\.com/(?:services|workflows|triggers)/[A-Za-z0-9+/]{43,56}",
        &["hooks.slack.com/"],
    ),
    (
        "sendgrid-key",
        "SendGrid key",
        r"\bSG\.[A-Za-z0-9=_.-]{66}",
        &["sg."],
    ),
    (
        "digitalocean-token",
        "DigitalOcean token",
        r"\bdo[opr]_v1_[a-f0-9]{64}",
        &["_v1_"],
    ),
    (
        "shopify-token",
        "Shopify token",
        r"\bshp(?:at|ca|pa|ss)_[a-fA-F0-9]{32}",
        &["shp"],
    ),
    (
        "linear-key",
        "Linear key",
        r"\blin_api_[A-Za-z0-9]{40}",
        &["lin_api_"],
    ),
    (
        "postman-key",
        "Postman key",
        r"\bPMAK-[a-fA-F0-9]{24}-[a-fA-F0-9]{34}",
        &["pmak-"],
    ),
    (
        "doppler-token",
        "Doppler token",
        r"\bdp\.pt\.[A-Za-z0-9]{43}",
        &["dp.pt."],
    ),
    (
        "databricks-token",
        "Databricks token",
        r"\bdapi[a-f0-9]{32}",
        &["dapi"],
    ),
    (
        "grafana-token",
        "Grafana token",
        r"\b(?:glc_[A-Za-z0-9+/]{32,400}={0,2}|glsa_[A-Za-z0-9]{32}_[A-Fa-f0-9]{8})",
        &["glc_", "glsa_"],
    ),
    (
        "1password-secret-key",
        "1Password secret key",
        r"\bA3-[A-Z0-9]{6}-(?:[A-Z0-9]{11}|[A-Z0-9]{6}-[A-Z0-9]{5})-[A-Z0-9]{5}-[A-Z0-9]{5}-[A-Z0-9]{5}\b",
        &["a3-"],
    ),
    (
        "1password-service-account-token",
        "1Password service account token",
        r"\bops_eyJ[A-Za-z0-9+/]{250,}={0,3}",
        &["ops_eyj"],
    ),
    (
        "adobe-client-secret",
        "Adobe client secret",
        r"\bp8e-[A-Za-z0-9]{32}\b",
        &["p8e-"],
    ),
    (
        "age-secret-key",
        "age secret key",
        r"AGE-SECRET-KEY-1[QPZRY9X8GF2TVDW0S3JN54KHCE6MUA7L]{58}",
        &["age-secret-key-1"],
    ),
    (
        "airtable-personal-access-token",
        "Airtable token",
        r"\bpat[A-Za-z0-9]{14}\.[a-f0-9]{64}\b",
        &["pat"],
    ),
    (
        "alibaba-access-key-id",
        "Alibaba Cloud access key",
        r"\bLTAI[A-Za-z0-9]{20}\b",
        &["ltai"],
    ),
    (
        "artifactory-api-key",
        "Artifactory key",
        r"\bAKCp[A-Za-z0-9]{69}\b",
        &["akcp"],
    ),
    (
        "artifactory-reference-token",
        "Artifactory token",
        r"\bcmVmd[A-Za-z0-9]{59}\b",
        &["cmvmd"],
    ),
    (
        "authress-service-client-access-key",
        "Authress key",
        r"\b(?:sc|ext|scauth|authress)_(?i:[a-z0-9]{5,30}\.[a-z0-9]{4,6}\.)acc[_-](?i:[a-z0-9-]{10,32}\.[a-z0-9+/_=-]{30,120})",
        &["acc_", "acc-"],
    ),
    (
        "aws-access-token",
        "AWS access key",
        r"\b(?:A3T[A-Z0-9]|ASIA|ABIA|ACCA)[A-Z2-7]{16}\b",
        &["a3t", "asia", "abia", "acca"],
    ),
    (
        "aws-amazon-bedrock-api-key",
        "Amazon Bedrock key",
        r"\b(?:ABSK[A-Za-z0-9+/]{109,269}={0,2}|bedrock-api-key-YmVkcm9jay5hbWF6b25hd3MuY29\x74)",
        &["absk", "bedrock-api-key-"],
    ),
    (
        "azure-ad-client-secret",
        "Azure AD client secret",
        r#"(?:^|[\\'"`\s>=:(,)])([a-zA-Z0-9_~.]{3}\dQ~[a-zA-Z0-9_~.-]{31,34})(?:$|[\\'"`\s<),])"#,
        &["q~"],
    ),
    (
        "clickhouse-cloud-api-secret-key",
        "ClickHouse key",
        r"\b4b1d[A-Za-z0-9]{38}\b",
        &["4b1d"],
    ),
    (
        "clojars-api-token",
        "Clojars token",
        r"(?i)CLOJARS_[a-z0-9]{60}",
        &["clojars_"],
    ),
    (
        "cloudflare-origin-ca-key",
        "Cloudflare origin CA key",
        r"\bv1\.0-[a-f0-9]{24}-[a-f0-9]{146}",
        &["v1.0-"],
    ),
    (
        "duffel-api-token",
        "Duffel token",
        r"duffel_(?:test|live)_[A-Za-z0-9_=-]{43}",
        &["duffel_"],
    ),
    (
        "dynatrace-api-token",
        "Dynatrace token",
        r"dt0c01\.[A-Za-z0-9]{24}\.[A-Za-z0-9]{64}",
        &["dt0c01."],
    ),
    (
        "easypost-api-token",
        "EasyPost token",
        r"\bEZ[AT]K[A-Za-z0-9]{54}\b",
        &["ezak", "eztk"],
    ),
    (
        "facebook-page-access-token",
        "Facebook token",
        r"\bEAA[MC][A-Za-z0-9]{100,}",
        &["eaam", "eaac"],
    ),
    (
        "flutterwave-key",
        "Flutterwave key",
        r"FLW(?:SECK_TEST-[A-Ha-h0-9]{32}-X|SECK_TEST-[A-Ha-h0-9]{12}|PUBK_TEST-[A-Ha-h0-9]{32}-X)",
        &["flwseck_test-", "flwpubk_test-"],
    ),
    (
        "flyio-access-token",
        "Fly.io token",
        r"\b(?:fo1_[A-Za-z0-9_-]{43}|fm1[ar]_[A-Za-z0-9+/]{100,}={0,3}|fm2_[A-Za-z0-9+/]{100,}={0,3})",
        &["fo1_", "fm1a_", "fm1r_", "fm2_"],
    ),
    (
        "frameio-api-token",
        "Frame.io token",
        r"fio-u-[A-Za-z0-9_=-]{64}",
        &["fio-u-"],
    ),
    (
        "gitlab-rrt",
        "GitLab runner registration token",
        r"GR134894\x31[A-Za-z0-9_-]{20}",
        &["gr1348941"],
    ),
    (
        "gitlab-session-cookie",
        "GitLab session cookie",
        r"_gitlab_session=[0-9a-z]{32}",
        &["_gitlab_session="],
    ),
    (
        "grafana-api-key",
        "Grafana key",
        r"(?i)\beyJrIjoi[A-Za-z0-9]{70,400}={0,3}",
        &["eyjrijoi"],
    ),
    (
        "harness-api-key",
        "Harness key",
        r"\b(?:pat|sat)\.[A-Za-z0-9_-]{22}\.[A-Za-z0-9]{24}\.[A-Za-z0-9]{20}",
        &["pat.", "sat."],
    ),
    (
        "hashicorp-tf-api-token",
        "Terraform Cloud token",
        r"(?i:[a-z0-9]{14})\.atlasv1\.(?i:[a-z0-9_=-]{60,70})",
        &[".atlasv1."],
    ),
    (
        "heroku-api-key-v2",
        "Heroku key",
        r"\bHRKU-AA[0-9a-zA-Z_-]{58}",
        &["hrku-aa"],
    ),
    (
        "huggingface-organization-api-token",
        "Hugging Face token",
        r"\bapi_org_[A-Za-z]{34}\b",
        &["api_org_"],
    ),
    (
        "infracost-api-token",
        "Infracost token",
        r"\bico-[A-Za-z0-9]{32}\b",
        &["ico-"],
    ),
    (
        "intra42-client-secret",
        "42 Intra secret",
        r"\bs-s4t2(?:ud|af)-[A-Fa-f0-9]{64}",
        &["s-s4t2"],
    ),
    (
        "maxmind-license-key",
        "MaxMind licence key",
        r"\b[A-Za-z0-9]{6}_[A-Za-z0-9]{29}_mmk\b",
        &["_mmk"],
    ),
    (
        "microsoft-teams-webhook",
        "Microsoft Teams webhook",
        r"https://[a-z0-9]+\.webhook\.office\.com/webhookb2/[a-z0-9]{8}-(?:[a-z0-9]{4}-){3}[a-z0-9]{12}@[a-z0-9]{8}-(?:[a-z0-9]{4}-){3}[a-z0-9]{12}/IncomingWebhook/[a-z0-9]{32}/[a-z0-9]{8}-(?:[a-z0-9]{4}-){3}[a-z0-9]{12}",
        &[".webhook.office.com/webhookb2/"],
    ),
    (
        "notion-api-token",
        "Notion token",
        r"\bntn_[0-9]{11}[A-Za-z0-9]{35}\b",
        &["ntn_"],
    ),
    (
        "octopus-deploy-api-key",
        "Octopus Deploy key",
        r"\bAPI-[A-Z0-9]{26}\b",
        &["api-"],
    ),
    (
        "openshift-user-token",
        "OpenShift token",
        r"\bsha256~[A-Za-z0-9_-]{43}",
        &["sha256~"],
    ),
    (
        "perplexity-api-key",
        "Perplexity key",
        r"\bpplx-[A-Za-z0-9]{48}\b",
        &["pplx-"],
    ),
    (
        "planetscale-token",
        "PlanetScale token",
        r"\bpscale_(?:tkn|oauth|pw)_[A-Za-z0-9_=.-]{32,64}",
        &["pscale_"],
    ),
    (
        "prefect-api-token",
        "Prefect token",
        r"\bpnu_[A-Za-z0-9]{36}\b",
        &["pnu_"],
    ),
    (
        "pulumi-api-token",
        "Pulumi token",
        r"\bpul-[a-f0-9]{40}\b",
        &["pul-"],
    ),
    (
        "readme-api-token",
        "ReadMe token",
        r"\brdme_[a-z0-9]{70}\b",
        &["rdme_"],
    ),
    (
        "rubygems-api-token",
        "RubyGems token",
        r"\brubygems_[a-f0-9]{48}\b",
        &["rubygems_"],
    ),
    (
        "scalingo-api-token",
        "Scalingo token",
        r"\btk-us-[A-Za-z0-9_-]{48}",
        &["tk-us-"],
    ),
    (
        "sendinblue-api-token",
        "Brevo key",
        r"\bxkeysib-[a-f0-9]{64}-[A-Za-z0-9]{16}\b",
        &["xkeysib-"],
    ),
    (
        "sentry-token",
        "Sentry token",
        r"\b(?:sntryu_[a-f0-9]{64}|sntrys_eyJpYXQiO[A-Za-z0-9+/]{10,200}(?:LCJyZWdpb25fdXJs|InJlZ2lvbl91cmwi|cmVnaW9uX3VybCI6)[A-Za-z0-9+/]{10,200}={0,2}_[A-Za-z0-9+/]{43})",
        &["sntryu_", "sntrys_eyjpyxqio"],
    ),
    (
        "settlemint-token",
        "SettleMint token",
        r"\bsm_(?:aat|pat|sat)_[A-Za-z0-9]{16}\b",
        &["sm_"],
    ),
    (
        "shippo-api-token",
        "Shippo token",
        r"\bshippo_(?:live|test)_[a-fA-F0-9]{40}\b",
        &["shippo_"],
    ),
    (
        "sidekiq-sensitive-url",
        "Sidekiq credentials in a URL",
        r"(?i)\bhttps?://[a-f0-9]{8}:[a-f0-9]{8}@(?:gems|enterprise)\.contribsys\.com",
        &[".contribsys.com"],
    ),
    (
        "slack-token",
        "Slack token",
        r"(?:\bxox(?:o-\d+-\d+-\d+-[a-fA-F0-9]+|e-\d-[A-Za-z0-9]{146}|e(?:-[0-9]{10,13}){3}-[A-Za-z0-9-]{28,34}|[ar]-(?:\d-)?[0-9a-zA-Z]{8,48})|(?i:\bxapp-\d-[a-z0-9]+-\d+-[a-z0-9]+))",
        &["xox", "xapp-"],
    ),
    (
        "sourcegraph-access-token",
        "Sourcegraph token",
        r"\bsgp_(?:[a-fA-F0-9]{16}_|local_)?[a-fA-F0-9]{40}\b",
        &["sgp_"],
    ),
    (
        "square-access-token",
        "Square token",
        r"\b(?:EAAA|sq0atp-)[A-Za-z0-9_-]{22,60}",
        &["eaaa", "sq0atp-"],
    ),
    (
        "stripe-access-token",
        "Stripe key",
        r"\b(?:sk|rk)_(?:test|live|prod)_[A-Za-z0-9]{10,99}\b",
        &["_test_", "_live_", "_prod_"],
    ),
    (
        "twilio-api-key",
        "Twilio key",
        r"\bSK[0-9a-fA-F]{32}\b",
        &["sk"],
    ),
    (
        "vault-token",
        "Vault token",
        r"\b(?:hvb\.[A-Za-z0-9_-]{138,300}|hvs\.[A-Za-z0-9_-]{90,120})",
        &["hvb.", "hvs."],
    ),
];

/// How a PII rule's candidate is checked beyond its pattern.
#[derive(Clone, Copy)]
enum Personal {
    Email,
    Card,
    Ssn,
    /// ISO 13616: a registered country's length, and mod-97.
    Iban,
    /// The UK National Insurance number: no check digit, so its allocation rules instead.
    UkNino,
    /// The Canadian Social Insurance Number: Luhn.
    CaSin,
    /// India's Aadhaar: Verhoeff.
    InAadhaar,
    /// Germany's Steuer-ID: ISO 7064 MOD 11,10 and its one repeated digit.
    DeSteuerId,
    /// Spain's DNI and NIE: the letter is the number mod 23.
    EsDni,
    /// Italy's codice fiscale: its check letter.
    ItCodiceFiscale,
    /// Brazil's CPF: two mod-11 check digits.
    BrCpf,
    /// The Dutch BSN: the 11-check.
    NlBsn,
}

/// How a national ID that is digits and nothing else is told from any other number: by the
/// name written in front of it — `BSN: `, `CPF `, `Aadhaar no. ` — and the separators it may
/// stand behind. The name is matched, the number alone is the finding (its capture group).
const ID_NAME_GAP: &str = r"(?:[ \t]*(?i:no|nr|number)\.?)?[^\w\n]{1,4}";

type PiiRule = (&'static str, &'static str, Regex, Personal);

/// [`pii`]'s rules before their patterns are compiled: what [`leak_rules`] lists, which a
/// process that only asks the rules' names (the project index's version, at every chat start)
/// never pays a compile of every pattern for (#5486).
fn pii_rules() -> [(&'static str, &'static str, String, Personal); 12] {
    [
            (
                "email",
                "an email address",
                r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*\.[A-Za-z]{2,}\b".to_owned(),
                Personal::Email,
            ),
            (
                "card-number",
                "a card number",
                r"\b(?:\d[ -]?){12,18}\d\b".to_owned(),
                Personal::Card,
            ),
            (
                "us-ssn",
                "an ID number (US SSN)",
                r"\b\d{3}-\d{2}-\d{4}\b".to_owned(),
                Personal::Ssn,
            ),
            (
                "iban",
                "an IBAN",
                r"\b([A-Z]{2}\d{2}(?:[A-Z0-9]{11,30}|(?: [A-Z0-9]{4}){2,7}(?: [A-Z0-9]{1,3})?))\b"
                    .to_owned(),
                Personal::Iban,
            ),
            (
                "uk-nino",
                "an ID number (UK National Insurance)",
                r"\b[A-CEGHJ-PR-TW-Z][A-CEGHJ-NPR-TW-Z] ?\d{2} ?\d{2} ?\d{2} ?[A-D]\b".to_owned(),
                Personal::UkNino,
            ),
            (
                "ca-sin",
                "an ID number (Canadian SIN)",
                format!(
                    r"\b(\d{{3}} \d{{3}} \d{{3}}|\d{{3}}-\d{{3}}-\d{{3}})\b|(?:\bSIN|(?i:\bsocial insurance))\b{ID_NAME_GAP}(\d{{9}}|\d{{3}}[ -]\d{{3}}[ -]\d{{3}})\b"
                ),
                Personal::CaSin,
            ),
            (
                "in-aadhaar",
                "an ID number (Aadhaar)",
                format!(
                    r"\b([2-9]\d{{3}} \d{{4}} \d{{4}}|[2-9]\d{{3}}-\d{{4}}-\d{{4}})\b|(?i:\baadhaa?r)\b{ID_NAME_GAP}([2-9]\d{{11}}|[2-9]\d{{3}}[ -]\d{{4}}[ -]\d{{4}})\b"
                ),
                Personal::InAadhaar,
            ),
            (
                "de-steuer-id",
                "an ID number (German tax ID)",
                format!(
                    r"\b([1-9]\d \d{{3}} \d{{3}} \d{{3}})\b|(?i:\bsteuer-?id(?:entifikationsnummer)?|\bidnr)\b{ID_NAME_GAP}([1-9]\d{{10}}|[1-9]\d \d{{3}} \d{{3}} \d{{3}})\b"
                ),
                Personal::DeSteuerId,
            ),
            (
                "es-dni",
                "an ID number (Spanish DNI/NIE)",
                r"\b(?:\d{8}|[XYZ]-?\d{7})-?[A-Z]\b".to_owned(),
                Personal::EsDni,
            ),
            (
                "it-codice-fiscale",
                "an ID number (Italian codice fiscale)",
                r"\b[A-Z]{6}[0-9LMNPQRSTUV]{2}[ABCDEHLMPRST][0-9LMNPQRSTUV]{2}[A-Z][0-9LMNPQRSTUV]{3}[A-Z]\b"
                    .to_owned(),
                Personal::ItCodiceFiscale,
            ),
            (
                "br-cpf",
                "an ID number (Brazilian CPF)",
                format!(
                    r"\b(\d{{3}}\.\d{{3}}\.\d{{3}}-\d{{2}})\b|(?i:\bcpf)\b{ID_NAME_GAP}(\d{{11}}|\d{{3}}\.\d{{3}}\.\d{{3}}-\d{{2}})\b"
                ),
                Personal::BrCpf,
            ),
            (
                "nl-bsn",
                "an ID number (Dutch BSN)",
                format!(
                    r"\b(\d{{4}}\.\d{{2}}\.\d{{3}})\b|(?i:\bbsn|\bburgerservicenummer)\b{ID_NAME_GAP}(\d{{9}}|\d{{4}}\.\d{{2}}\.\d{{3}})\b"
                ),
                Personal::NlBsn,
            ),
    ]
}

fn pii() -> &'static [PiiRule] {
    static ONCE: OnceLock<Vec<PiiRule>> = OnceLock::new();
    ONCE.get_or_init(|| {
        pii_rules()
            .into_iter()
            .map(|(id, kind, pattern, check)| {
                (
                    id,
                    kind,
                    Regex::new(&pattern).expect("a pattern this module wrote"),
                    check,
                )
            })
            .collect()
    })
}

fn gitleaks() -> &'static [(&'static str, &'static str, Regex)] {
    static ONCE: OnceLock<Vec<(&'static str, &'static str, Regex)>> = OnceLock::new();
    ONCE.get_or_init(|| {
        GITLEAKS
            .iter()
            .map(|(id, kind, pattern, _)| {
                (
                    *id,
                    *kind,
                    Regex::new(pattern).expect("a pattern this module wrote"),
                )
            })
            .collect()
    })
}

/// [`GITLEAKS`]' keywords as one set, each read in either case as a `(?i)` pattern reads its
/// marker, beside the index of the rule each keyword stands for. One pass of the set over a line
/// says which rules it can hold (#1800).
fn vendor_keywords() -> &'static (regex::RegexSet, Vec<usize>) {
    static ONCE: OnceLock<(regex::RegexSet, Vec<usize>)> = OnceLock::new();
    ONCE.get_or_init(|| {
        let (rules, patterns): (Vec<usize>, Vec<String>) = GITLEAKS
            .iter()
            .enumerate()
            .flat_map(|(rule, (.., keywords))| {
                keywords
                    .iter()
                    .map(move |keyword| (rule, format!("(?i){}", regex::escape(keyword))))
            })
            .unzip();
        let set = regex::RegexSet::new(patterns).expect("a pattern this module wrote");
        (set, rules)
    })
}

/// The [`pii`] rules as one set, asked once for which of them a line holds at all: a rule the
/// set does not name is not run on that line (#1800). The set matches a pattern exactly where
/// that pattern alone does, so no rule is narrowed.
fn pii_set() -> &'static regex::RegexSet {
    static ONCE: OnceLock<regex::RegexSet> = OnceLock::new();
    ONCE.get_or_init(|| {
        regex::RegexSet::new(pii().iter().map(|(_, _, rx, _)| rx.as_str()))
            .expect("the patterns pii() compiled")
    })
}

/// The prefixes whose token body is letters and digits only, each with that body. npm's token
/// is `npm_` and 36 letters and digits (npm's "About access tokens"), while npm and pnpm read
/// their own settings from variables spelled `npm_config_<name>` — `npm_` and an underscore-
/// joined name the general body would take for a token (#1364). The floor stays the general
/// sixteen, so a truncated token is still found.
const ALPHANUMERIC_BODY: [(&str, &str); 1] = [("npm_", "[A-Za-z0-9]{16,}")];

fn prefixed_token() -> &'static Regex {
    static TOKEN: OnceLock<Regex> = OnceLock::new();
    TOKEN.get_or_init(|| {
        let prefixes: Vec<String> = CREDENTIAL_PREFIXES
            .iter()
            .filter(|p| !ALPHANUMERIC_BODY.iter().any(|(own, _)| own == *p))
            .map(|p| regex::escape(p))
            .collect();
        let alphanumeric: Vec<String> = ALPHANUMERIC_BODY
            .iter()
            .map(|(prefix, body)| format!("{}{body}", regex::escape(prefix)))
            .collect();
        // The token is its own group: the class in front of it consumes the character before
        // it, which is the newline when a token opens its line.
        Regex::new(&format!(
            r"(?:^|[^A-Za-z0-9_-])(?P<token>(?:{})[A-Za-z0-9_-]{{16,}}|{})",
            prefixes.join("|"),
            alphanumeric.join("|")
        ))
        .expect("a pattern this module wrote")
    })
}

/// An address that names nobody: a documentation or private-use domain (RFC 2606, RFC 6761,
/// `.internal`, `.local`, `localhost.localdomain`), a no-reply sender, `git@<host>`, which is an
/// SSH remote and not a mailbox, or an image's scale suffix (`logo@2x.png`).
pub fn names_nobody(address: &str) -> bool {
    let (local, domain) = address.rsplit_once('@').unwrap_or(("", address));
    let (local, domain) = (local.to_ascii_lowercase(), domain.to_ascii_lowercase());
    let reserved = [
        "example.com",
        "example.net",
        "example.org",
        "noreply.github.com",
    ]
    .iter()
    .any(|d| domain == *d || domain.ends_with(&format!(".{d}")));
    let tld = domain.rsplit('.').next().unwrap_or("");
    reserved
        || matches!(
            tld,
            "test" | "invalid" | "localhost" | "localdomain" | "example" | "local" | "internal"
        )
        || local.starts_with("noreply")
        || local.starts_with("no-reply")
        || local == "git"
        || a_scale_suffix(&domain)
}

/// `2x.png`, `3x.webp`, `1.5x.jpg`: what follows the `@` in an image asset's name. Only an
/// image's extension, so `ada@2x.dev` is still somebody's address.
fn a_scale_suffix(domain: &str) -> bool {
    static ONCE: OnceLock<Regex> = OnceLock::new();
    ONCE.get_or_init(|| {
        Regex::new(r"^[0-9]+(?:\.[0-9]+)?x\.(?:png|jpe?g|gif|webp|avif|svg|ico|bmp|tiff?|heic)$")
            .expect("a pattern this module wrote")
    })
    .is_match(domain)
}

/// A card number: 13 to 19 digits under a known issuer prefix, passing the Luhn check.
fn a_card(candidate: &str) -> bool {
    let digits: Vec<u32> = candidate.chars().filter_map(|c| c.to_digit(10)).collect();
    let n = digits.len();
    let head = |k: usize| digits.iter().take(k).fold(0, |acc, d| acc * 10 + d);
    let issuer = match digits.first() {
        Some(4) => matches!(n, 13 | 16 | 19),
        Some(3) => n == 15 && matches!(head(2), 34 | 37),
        Some(5) => n == 16 && (51..=55).contains(&head(2)),
        Some(2) => n == 16 && (2221..=2720).contains(&head(4)),
        Some(6) => (16..=19).contains(&n) && (head(4) == 6011 || head(2) == 65),
        _ => false,
    };
    issuer && luhn(&digits)
}

/// A US SSN the Social Security Administration could have issued: no area 000, 666 or 9xx, no
/// group 00, no serial 0000.
fn an_ssn(candidate: &str) -> bool {
    let mut parts = candidate.split('-');
    let (Some(area), Some(group), Some(serial)) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    area != "000" && area != "666" && !area.starts_with('9') && group != "00" && serial != "0000"
}

/// Whether a number found on `line` is a number of its own and not three groups of a longer
/// run of groups, such as a phone number or another country's ID: no digit joined to it by a
/// separator on either side.
fn standing_alone(line: &str, hit: &regex::Match<'_>) -> bool {
    let joined = |mut chars: std::str::Chars<'_>, from_end: bool| {
        let mut next = || {
            if from_end {
                chars.next_back()
            } else {
                chars.next()
            }
        };
        match (next(), next()) {
            (Some(sep), Some(d)) => matches!(sep, ' ' | '-' | '.' | '/') && d.is_ascii_digit(),
            _ => false,
        }
    };
    !joined(line[..hit.start()].chars(), true) && !joined(line[hit.end()..].chars(), false)
}

/// Whether a number found on `line` is a piece of something else, which no card or ID number
/// written for a person to read is (#5822):
///
/// - **a name's part**: joined by `-` or `_` to a letter or digit on either side, as in a file's
///   or branch's slug (a session file named for the issues it closed, a branch named for a PR list);
/// - **a decimal's part**: after a digit and `.`, or before `.` and a digit, as in a float's
///   fraction (a cost in dollars);
/// - **an issue or PR number**: straight after `#` (a list of PR numbers).
///
/// A card or ID in prose stands behind a space, a colon or a bracket, so it is still found.
fn part_of_something_else(line: &str, hit: &regex::Match<'_>) -> bool {
    let mut before = line[..hit.start()].chars().rev();
    let mut after = line[hit.end()..].chars();
    let joined = |sep: Option<char>, next: Option<char>| match (sep, next) {
        (Some('-' | '_'), Some(c)) => c.is_ascii_alphanumeric(),
        (Some('.'), Some(c)) => c.is_ascii_digit(),
        _ => false,
    };
    let (b1, b2) = (before.next(), before.next());
    let (a1, a2) = (after.next(), after.next());
    b1 == Some('#') || joined(b1, b2) || joined(a1, a2)
}

/// Whether `caps` matched a rule's named form, the number behind the name it is written after
/// (`Aadhaar: …`): a rule with two groups holds its bare form in the first and its named form in
/// the second.
fn named_form(caps: &regex::Captures<'_>) -> bool {
    caps.len() > 2 && caps.get(1).is_none()
}

/// The digits of `candidate`, its separators left out.
fn digits_of(candidate: &str) -> Vec<u32> {
    candidate.chars().filter_map(|c| c.to_digit(10)).collect()
}

/// The Luhn check over `digits`, the last one the check digit.
fn luhn(digits: &[u32]) -> bool {
    digits
        .iter()
        .rev()
        .enumerate()
        .map(|(i, d)| match (i % 2, d * 2) {
            (0, _) => *d,
            (_, doubled) if doubled > 9 => doubled - 9,
            (_, doubled) => doubled,
        })
        .sum::<u32>()
        % 10
        == 0
}

/// Every country in the SWIFT IBAN registry with its IBAN's length. A country not listed is
/// not an IBAN, so an IBAN-shaped run under any two letters is not found.
const IBAN_LENGTHS: &str = "AD24 AE23 AL28 AT20 AZ28 BA20 BE16 BG22 BH22 BI27 BR29 BY28 CH21 \
CR22 CY28 CZ24 DE22 DJ27 DK18 DO28 EE20 EG29 ES24 FI18 FK18 FO18 FR27 GB22 GE22 GI23 GL18 GR27 \
GT28 HR21 HU28 IE22 IL23 IQ23 IS26 IT27 JO30 KW30 KZ20 LB28 LC32 LI21 LT20 LU20 LV21 LY25 MC27 \
MD24 ME22 MK19 MN20 MR27 MT31 MU30 NI28 NL18 NO15 OM23 PK24 PL28 PS29 PT25 QA29 RO24 RS22 RU33 \
SA24 SC31 SD18 SE24 SI19 SK24 SM27 SO23 ST25 SV28 TL23 TN24 TR26 UA29 VA22 VG24 XK20 YE30";

/// An IBAN: a registered country, that country's length, and ISO 7064 mod-97 equal to 1.
fn an_iban(candidate: &str) -> bool {
    let compact: String = candidate.chars().filter(|c| *c != ' ').collect();
    let (Some(country), true) = (compact.get(..2), compact.len() > 4) else {
        return false;
    };
    let registered = IBAN_LENGTHS.split_whitespace().any(|entry| {
        entry.get(..2) == Some(country) && entry[2..].parse::<usize>().ok() == Some(compact.len())
    });
    let mut rotated = compact[4..].chars().chain(compact[..4].chars());
    let remainder = rotated.try_fold(0u32, |acc, c| {
        let value = c.to_digit(36)?;
        Some(if value < 10 {
            (acc * 10 + value) % 97
        } else {
            (acc * 100 + value) % 97
        })
    });
    registered && remainder == Some(1)
}

/// A UK National Insurance number as HMRC allocates them: neither letter of the prefix D, F, I,
/// Q, U or V, the second not O, none of the prefixes BG, GB, KN, NK, NT, TN or ZZ, a suffix A
/// to D (the pattern holds those), and spaced either everywhere or nowhere.
fn a_nino(candidate: &str) -> bool {
    let spaces = candidate.chars().filter(|c| *c == ' ').count();
    !matches!(
        candidate.get(..2),
        Some("BG" | "GB" | "KN" | "NK" | "NT" | "TN" | "ZZ")
    ) && matches!(spaces, 0 | 4)
}

/// A Canadian SIN: nine digits, not all zero, that pass Luhn.
fn a_sin(candidate: &str) -> bool {
    let digits = digits_of(candidate);
    digits.len() == 9 && digits.iter().any(|d| *d != 0) && luhn(&digits)
}

/// An Aadhaar number: twelve digits, the first 2 to 9 (the pattern holds that), passing the
/// Verhoeff check.
fn an_aadhaar(candidate: &str) -> bool {
    const D: [[u8; 10]; 10] = [
        [0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
        [1, 2, 3, 4, 0, 6, 7, 8, 9, 5],
        [2, 3, 4, 0, 1, 7, 8, 9, 5, 6],
        [3, 4, 0, 1, 2, 8, 9, 5, 6, 7],
        [4, 0, 1, 2, 3, 9, 5, 6, 7, 8],
        [5, 9, 8, 7, 6, 0, 4, 3, 2, 1],
        [6, 5, 9, 8, 7, 1, 0, 4, 3, 2],
        [7, 6, 5, 9, 8, 2, 1, 0, 4, 3],
        [8, 7, 6, 5, 9, 3, 2, 1, 0, 4],
        [9, 8, 7, 6, 5, 4, 3, 2, 1, 0],
    ];
    const P: [[u8; 10]; 8] = [
        [0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
        [1, 5, 7, 6, 2, 8, 3, 0, 9, 4],
        [5, 8, 0, 3, 7, 9, 6, 1, 4, 2],
        [8, 9, 1, 6, 0, 4, 3, 5, 2, 7],
        [9, 4, 5, 3, 1, 2, 6, 8, 7, 0],
        [4, 2, 8, 6, 5, 7, 3, 9, 0, 1],
        [2, 7, 9, 3, 8, 0, 6, 4, 1, 5],
        [7, 0, 4, 6, 9, 1, 3, 2, 5, 8],
    ];
    let digits = digits_of(candidate);
    digits.len() == 12
        && digits.iter().rev().enumerate().fold(0u8, |check, (i, d)| {
            D[usize::from(check)][usize::from(P[i % 8][*d as usize])]
        }) == 0
}

/// A German Steuer-ID: eleven digits, the first not 0; in the first ten exactly one digit
/// appears twice or three times and every other at most once; the last the ISO 7064
/// MOD 11,10 check digit of the first ten.
fn a_steuer_id(candidate: &str) -> bool {
    let digits = digits_of(candidate);
    if digits.len() != 11 || digits[0] == 0 {
        return false;
    }
    let mut counts = [0u8; 10];
    for d in &digits[..10] {
        counts[*d as usize] += 1;
    }
    let repeated: Vec<u8> = counts.iter().copied().filter(|n| *n > 1).collect();
    if !matches!(repeated.as_slice(), [2] | [3]) {
        return false;
    }
    let product = digits[..10].iter().fold(10u32, |product, d| {
        let sum = match (d + product) % 10 {
            0 => 10,
            sum => sum,
        };
        (sum * 2) % 11
    });
    let check = match 11 - product {
        10 => 0,
        check => check,
    };
    check == digits[10]
}

/// A Spanish DNI or NIE: its letter is the number mod 23, an NIE's X, Y or Z read as 0, 1 or 2.
fn a_dni(candidate: &str) -> bool {
    const LETTERS: &[u8; 23] = b"TRWAGMYFPDXBNJZSQVHLCKE";
    let compact: Vec<char> = candidate.chars().filter(|c| *c != '-').collect();
    let Some((letter, number)) = compact.split_last() else {
        return false;
    };
    let number = number.iter().try_fold(0u32, |acc, c| {
        let value = match c {
            'X' => 0,
            'Y' => 1,
            'Z' => 2,
            c => c.to_digit(10)?,
        };
        Some(acc * 10 + value)
    });
    number.is_some_and(|n| char::from(LETTERS[(n % 23) as usize]) == *letter)
}

/// An Italian codice fiscale: its sixteenth character is the check letter of the first fifteen.
///
/// **Its digits are replaced by letters only from the right** (omocodia): the code issued on a
/// clash replaces the last digit first, then the one before it, and never all seven. So a run of
/// letters where digits go is one only as a suffix of the digits' places, after at least one
/// digit; sixteen letters, such as a run of image data read as text, are not a code.
fn a_codice_fiscale(candidate: &str) -> bool {
    const ODD: [u32; 26] = [
        1, 0, 5, 7, 9, 13, 15, 17, 19, 21, 2, 4, 18, 20, 11, 3, 6, 8, 12, 14, 16, 10, 22, 25, 24,
        23,
    ];
    const DIGIT_PLACES: [usize; 7] = [6, 7, 9, 10, 12, 13, 14];
    let chars: Vec<char> = candidate.chars().collect();
    if chars.len() != 16 {
        return false;
    }
    let replaced = DIGIT_PLACES
        .iter()
        .position(|&at| !chars[at].is_ascii_digit())
        .unwrap_or(DIGIT_PLACES.len());
    if replaced == 0
        || DIGIT_PLACES[replaced..]
            .iter()
            .any(|&at| chars[at].is_ascii_digit())
    {
        return false;
    }
    // A digit counts as the letter of the same place in the alphabet, 0 as A.
    let value = |c: char| match c.to_digit(10) {
        Some(d) => d,
        None => u32::from(c) - u32::from('A'),
    };
    let sum: u32 = chars[..15]
        .iter()
        .enumerate()
        .map(|(i, c)| {
            if i % 2 == 0 {
                ODD[value(*c) as usize]
            } else {
                value(*c)
            }
        })
        .sum();
    char::from(b'A' + (sum % 26) as u8) == chars[15]
}

/// A Brazilian CPF: eleven digits, not one digit repeated, both mod-11 check digits right.
fn a_cpf(candidate: &str) -> bool {
    let digits = digits_of(candidate);
    if digits.len() != 11 || digits.iter().all(|d| *d == digits[0]) {
        return false;
    }
    [9usize, 10].iter().all(|&k| {
        let weighted: u32 = digits[..k]
            .iter()
            .enumerate()
            .map(|(i, d)| d * (k as u32 + 1 - i as u32))
            .sum();
        let check = match weighted % 11 {
            0 | 1 => 0,
            rest => 11 - rest,
        };
        check == digits[k]
    })
}

/// A Dutch BSN: nine digits, not all zero, passing the 11-check (weights 9 to 2, and -1 on the
/// last digit).
fn a_bsn(candidate: &str) -> bool {
    let digits = digits_of(candidate);
    if digits.len() != 9 || digits.iter().all(|d| *d == 0) {
        return false;
    }
    let weighted: i64 = digits[..8]
        .iter()
        .enumerate()
        .map(|(i, d)| i64::from(*d) * (9 - i as i64))
        .sum::<i64>()
        - i64::from(digits[8]);
    weighted % 11 == 0
}

/// Everything on one line a commit would publish: [`token_kind`]'s shapes, gitleaks' vendor
/// shapes ([`GITLEAKS`]), and personal data — an email address, a card number, an IBAN, an ID
/// number of one of the nine kinds [`pii`] knows, each held to its own check. In the order they sit on the line; where two overlap, the earlier one is kept.
///
/// What an agent's diff is checked with before it is committed (SQ-16). **Not** the plane
/// save's rule ([`found`]): that one refuses `password: String`, which is ordinary code.
pub fn leaks(line: &str) -> Vec<Leak> {
    kept(every_leak(line, Reach::Refused))
}

/// [`leaks`]' answer from every hit on its line: in order, the earlier of two overlapping kept.
fn kept(mut all: Vec<Leak>) -> Vec<Leak> {
    all.sort_by_key(|leak| (leak.span.start, std::cmp::Reverse(leak.span.end)));
    let mut kept: Vec<Leak> = Vec::new();
    for leak in all {
        if kept
            .last()
            .is_none_or(|last| leak.span.start >= last.span.end)
        {
            kept.push(leak);
        }
    }
    kept
}

/// Every stretch of `line` that any of [`leaks`]' rules matches, as written and through its
/// escapes ([`escaped_leaks`], escapes and all, #1315), overlapping ones joined into one, in
/// order, each with the kind of the rule that starts it. For a caller that masks: [`leaks`]
/// keeps the earlier of two overlapping hits whole, which can leave the tail of the later one
/// outside every span.
pub fn leak_spans(line: &str) -> Vec<(std::ops::Range<usize>, &'static str)> {
    spans_of(line, every_leak(line, Reach::Masked))
}

/// Every stretch of `text` that is a credential by its shape alone: [`leak_spans`] with none of
/// the personal-data rules, for a text whose lines were joined, where the end of one line beside
/// the start of the next would read as an address or a number nobody wrote.
pub fn key_spans(text: &str) -> Vec<std::ops::Range<usize>> {
    joined(impersonal_leaks(text, true, Reach::Masked))
        .into_iter()
        .map(|(span, _)| span)
        .collect()
}

/// Whether `text` holds a word one of the vendors' rules is known by: without one, no such rule
/// finds anything in it, nor in any part of it.
pub fn names_a_vendors_key(text: &str) -> bool {
    vendor_keywords().0.is_match(text)
}

/// Whether `text` holds the beginning of a credential known by how it begins: a prefix of
/// [`CREDENTIAL_PREFIXES`], AgentMail's, or a vendor's ([`names_a_vendors_key`]).
pub fn begins_a_key(text: &str) -> bool {
    CREDENTIAL_PREFIXES.iter().any(|one| text.contains(one))
        || text.contains("am_us_")
        || names_a_vendors_key(text)
}

/// [`leak_spans`] of `text`, then of each of its lines (split after each `\n`), each line's
/// spans moved to where the line sits in `text`: what a caller that masks a text the way a save
/// reads it, whole and a line at a time, asks.
///
/// The answer is that of asking [`leak_spans`] each time, span for span and in the same order,
/// and is cheaper: the personal-data rules are asked of each line only, and their hits on the
/// whole text are read from the lines' ([`personal_leaks`] says why that is the same). Over a
/// whole text those rules cost the most of all: their `\b` is Unicode's, which `regex`'s fast
/// engine gives up on at the first character that is not ASCII, so a text of a few hundred lines
/// was read by its slowest engine from end to end (#5672).
pub fn leak_spans_whole_and_by_line(text: &str) -> Vec<(std::ops::Range<usize>, &'static str)> {
    let mut by_line: Vec<Vec<(std::ops::Range<usize>, &'static str)>> = Vec::new();
    let mut whole_personal: Vec<(usize, Leak)> = Vec::new();
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let personal = personal_leaks(line, true);
        whole_personal.extend(personal.iter().map(|(rule, leak)| {
            (
                *rule,
                Leak {
                    span: leak.span.start + at..leak.span.end + at,
                    ..leak.clone()
                },
            )
        }));
        let mut all = impersonal_leaks(line, true, Reach::Masked);
        all.extend(personal.into_iter().map(|(_, leak)| leak));
        by_line.push(
            spans_of(line, all)
                .into_iter()
                .map(|(span, kind)| (span.start + at..span.end + at, kind))
                .collect(),
        );
        at += line.len();
    }
    // In the order the whole text's own search finds them: by rule, then along the text. The sort
    // is stable, and each line's hits are already in that order.
    whole_personal.sort_by_key(|(rule, _)| *rule);
    let mut whole = impersonal_leaks(text, true, Reach::Masked);
    whole.extend(whole_personal.into_iter().map(|(_, leak)| leak));
    let mut spans = spans_of(text, whole);
    spans.extend(by_line.into_iter().flatten());
    spans
}

/// [`leak_spans`] of `line`, given every hit of every rule on it ([`every_leak`]).
fn spans_of(line: &str, mut all: Vec<Leak>) -> Vec<(std::ops::Range<usize>, &'static str)> {
    // What the escaped readings are measured against is the same hits, kept as [`leaks`]
    // keeps them, so no rule is asked of the line twice.
    let escaped = escaped_leaks_beside(line, Reach::Masked, || kept(all.clone()));
    all.extend(escaped.into_iter().map(|(leak, _)| leak));
    joined(all)
}

/// `all`'s spans in order, each run of overlapping ones joined into one.
fn joined(mut all: Vec<Leak>) -> Vec<(std::ops::Range<usize>, &'static str)> {
    all.sort_by_key(|leak| (leak.span.start, std::cmp::Reverse(leak.span.end)));
    let mut joined: Vec<(std::ops::Range<usize>, &'static str)> = Vec::new();
    for leak in all {
        match joined.last_mut() {
            Some((span, _)) if leak.span.start < span.end => span.end = span.end.max(leak.span.end),
            _ => joined.push((leak.span, leak.kind)),
        }
    }
    joined
}

/// Every hit of every rule [`leaks`] runs, overlaps and all, in no order.
fn every_leak(line: &str, reach: Reach) -> Vec<Leak> {
    every_leak_of(line, true, reach)
}

/// What a caller does with a hit, which says whether the rules are asked as ADR 0141 narrowed
/// them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reach {
    /// It refuses what it finds: words behind `sk-` and a PEM header with no key under it are
    /// let through.
    Refused,
    /// It hides what it finds on a screen or in a log, where hiding a name costs nothing: every
    /// match of the patterns.
    Masked,
}

/// [`every_leak`]. When `prefiltered`, a vendor rule is asked only of a line that holds one of
/// its keywords ([`vendor_keywords`]) and a personal-data rule only of a line [`pii_set`] says
/// it matches; otherwise every rule is asked of every line, which is what a test holds the
/// prefilter to.
fn every_leak_of(line: &str, prefiltered: bool, reach: Reach) -> Vec<Leak> {
    let mut all = impersonal_leaks(line, prefiltered, reach);
    all.extend(
        personal_leaks(line, prefiltered)
            .into_iter()
            .map(|(_, leak)| leak),
    );
    all
}

/// The hits on `line` of every rule but the personal-data ones ([`personal_leaks`]): the
/// credential shapes, the forge prefixes and the vendor shapes, in that order.
fn impersonal_leaks(line: &str, prefiltered: bool, reach: Reach) -> Vec<Leak> {
    let wide = reach == Reach::Masked;
    let mut all: Vec<Leak> = Vec::new();
    for &(rule, kind, ref rx, _) in compiled() {
        if rule.is_a_key() {
            all.extend(
                rx.find_iter(line)
                    .filter(|hit| wide || holds_its_key(rule, line, hit.end()))
                    .map(|hit| Leak {
                        rule: rule.id(),
                        kind,
                        span: hit.range(),
                    }),
            );
        }
    }
    all.extend(
        prefixed_token()
            .captures_iter(line)
            .filter_map(|caps| caps.name("token"))
            .filter(|hit| wide || !is_words_behind_sk(hit.as_str()))
            .map(|hit| Leak {
                rule: FORGE_TOKEN.0,
                kind: FORGE_TOKEN.1,
                span: hit.range(),
            }),
    );
    let (keywords, rule_of) = vendor_keywords();
    let mut asked = [!prefiltered; GITLEAKS.len()];
    if prefiltered {
        for keyword in keywords.matches(line).iter() {
            asked[rule_of[keyword]] = true;
        }
    }
    for ((id, kind, rx), asked) in gitleaks().iter().zip(asked) {
        if !asked {
            continue;
        }
        all.extend(rx.captures_iter(line).map(|caps| Leak {
            rule: id,
            kind,
            span: the_finding(&caps).range(),
        }));
    }
    all
}

/// The hits of [`pii`]'s rules on `line`, each beside the index of its rule, in the order of
/// the rules and, within one, of the line. The rest of [`every_leak_of`].
///
/// **No hit of these rules holds a line break**, which is what lets a caller read a text's hits
/// from its lines' ([`leak_spans_whole_and_by_line`]): no pattern has a class or a literal that
/// takes `\n`, an `^` or a `$`, and a `\b` at either end of a line reads a line break or the
/// end of the text, neither of them a word character; [`standing_alone`] reads no further than
/// that break either. `every_personal_rule_stops_at_a_line_break` holds the patterns to it.
fn personal_leaks(line: &str, prefiltered: bool) -> Vec<(usize, Leak)> {
    let mut all: Vec<(usize, Leak)> = Vec::new();
    let held = prefiltered.then(|| pii_set().matches(line));
    for (at, (id, kind, rx, check)) in pii().iter().enumerate() {
        if held.as_ref().is_some_and(|held| !held.matched(at)) {
            continue;
        }
        all.extend(
            rx.captures_iter(line)
                .filter_map(|caps| {
                    let hit = the_finding(&caps);
                    // A bare number of digits only, not a piece of a name or a decimal (#5822).
                    let bare = || !named_form(&caps) && !part_of_something_else(line, &hit);
                    let id = |valid: fn(&str) -> bool| {
                        standing_alone(line, &hit)
                            && (named_form(&caps) || bare())
                            && valid(hit.as_str())
                    };
                    let found = match check {
                        Personal::Email => !names_nobody(hit.as_str()),
                        Personal::Card => bare() && a_card(hit.as_str()),
                        Personal::Ssn => an_ssn(hit.as_str()),
                        Personal::Iban => an_iban(hit.as_str()),
                        Personal::UkNino => a_nino(hit.as_str()),
                        Personal::CaSin => id(a_sin),
                        Personal::InAadhaar => id(an_aadhaar),
                        Personal::DeSteuerId => id(a_steuer_id),
                        Personal::EsDni => a_dni(hit.as_str()),
                        Personal::ItCodiceFiscale => a_codice_fiscale(hit.as_str()),
                        Personal::BrCpf => id(a_cpf),
                        Personal::NlBsn => id(a_bsn),
                    };
                    found.then_some(hit)
                })
                .map(|hit| {
                    (
                        at,
                        Leak {
                            rule: id,
                            kind,
                            span: hit.range(),
                        },
                    )
                }),
        );
    }
    all
}

/// What a rule found: its first capture group that took part, or the whole match for a rule
/// without one. A group holds the value when the pattern reads what stands around it — the name
/// in front of an ID number, the delimiter in front of a token — to know where it starts.
fn the_finding<'h>(caps: &regex::Captures<'h>) -> regex::Match<'h> {
    caps.iter()
        .skip(1)
        .flatten()
        .next()
        .or_else(|| caps.get(0))
        .expect("group 0 is always set on a match")
}

/// The most characters of a masked value drawn; a longer one says its length instead.
const MASK_WIDTH: usize = 32;

/// `value` with all but a short head replaced by `*`, for a caller that has to say WHICH
/// value it refused without saying what it is. A value under twelve characters keeps nothing.
pub fn masked(value: &str) -> String {
    let n = value.chars().count();
    let keep = if n < 12 { 0 } else { (n / 6).min(4) };
    let shown = n.min(MASK_WIDTH);
    let mut out: String = value.chars().take(keep).collect();
    out.push_str(&"*".repeat(shown - keep));
    if n > MASK_WIDTH {
        out.push_str(&format!("… ({n} characters)"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_is_recognised_and_named_without_its_value() {
        for (text, kind) in [
            ("key: am_us_abcd1234", "AgentMail key"),
            ("jwt eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0", "JWT"),
            ("-----BEGIN OPENSSH PRIVATE KEY-----", "private key (PEM)"),
            ("aws AKIAIOSFODNN7EXAMPLE", "AWS access key"),
            ("password: hunter2is", "credential assignment"),
            ("API_KEY=abcdefgh", "credential assignment"),
            ("  Token : 'six4chars'", "credential assignment"),
        ] {
            assert_eq!(secret_kind(text), Some(kind), "{text}");
        }
    }

    #[test]
    fn ordinary_prose_and_a_short_value_are_not_a_secret() {
        for text in [
            "a note about the deploy token, without one",
            "token: x",
            "password:",
            "# secret = tbd",
            "",
        ] {
            assert_eq!(secret_kind(text), None, "{text}");
        }
    }

    /// A literal value shaped like a token, built from parts so this file holds none (#7628).
    fn literal() -> String {
        ["x9f2", "k1m7", "q4w8"].concat()
    }

    /// A forge-prefixed token, built from parts.
    fn forge_token() -> String {
        ["gh", "p_", "Ab3dE6gH9jK2mN5pQ8sT1vW4yZ7bC0eF3hJ6"].concat()
    }

    #[test]
    fn prose_ending_in_a_key_word_and_a_colon_takes_no_value_from_a_command_line_below() {
        // #7628: the separator's blanks ran across the line break, so the next line's first
        // word was this line's value.
        let snippet = "TOKEN=$(awk '/token:/ {print $2}' ~/.config/glab-cli/config.yml)";
        let prose = "a tool keeps its token in the file and reads it back with token =";
        for text in [
            format!("a tool keeps its token:\n{snippet}\n"),
            format!("a tool keeps its token:\r\n{snippet}\r\n"),
            "the password:\nexport X=\"$(pass show deploy)\"\n".to_owned(),
            format!("{prose}\nTOKEN=\"$(tool config get token)\"\n"),
            // Two or more words below are prose, however long the first.
            format!("the password:\n{} and more\n", literal()),
        ] {
            assert_eq!(secret_kind(&text), None, "{text:?}");
            assert_eq!(found(&text), None, "{text:?}");
        }
    }

    #[test]
    fn a_lone_value_alone_on_the_next_line_is_still_a_credential() {
        let value = literal();
        for text in [
            format!("Password:\n{value}\n"),
            format!("Password:\r\n{value}\r\n"),
            format!("token:\n  {value}\n"),
            format!("the password =\n{value}\n"),
            format!("secret: \n{value}"),
        ] {
            assert_eq!(
                secret_kind(&text),
                Some("credential assignment"),
                "{text:?}"
            );
        }
        // A second break is a gap, not a value below.
        assert_eq!(secret_kind(&format!("token:\n\n{value}\n")), None);
    }

    #[test]
    fn a_lone_carriage_return_is_a_blank_round_the_separator() {
        let value = literal();
        for text in [
            format!("token:\r{value}"),
            format!("token\r=\r{value}"),
            format!("token = {value}\r\n"),
        ] {
            assert_eq!(
                secret_kind(&text),
                Some("credential assignment"),
                "{text:?}"
            );
        }
    }

    #[test]
    fn a_command_substitution_is_not_a_credential_assignment() {
        for text in [
            "TOKEN=$(awk '/token:/ {print $2}' ~/.config/glab-cli/config.yml)",
            "token: $(glab config get token --host gitlab.example.com)",
            "export GITLAB_TOKEN=\"$(grep -m1 token ~/.config/glab-cli/config.yml | cut -d' ' -f2)\"",
            "token = \"$(glab config get token)\"",
        ] {
            assert_eq!(secret_kind(text), None, "{text}");
        }
    }

    #[test]
    fn a_real_assignment_is_still_caught_with_its_value_on_the_line() {
        let value = literal();
        for text in [
            format!("TOKEN={value}"),
            format!("token: {value}"),
            format!("token:\t{value}"),
            format!("token:\u{a0}{value}"),
            format!("token\u{1c}=\u{1c}{value}"),
            format!("token = {value}\r\n"),
            format!("a tool keeps its token:\ntoken: {value}\n"),
            format!("note\nPASSWORD =   '{value}'\n"),
        ] {
            assert_eq!(
                secret_kind(&text),
                Some("credential assignment"),
                "{text:?}"
            );
        }
    }

    #[test]
    fn a_forge_token_below_a_yaml_key_is_still_caught_by_its_prefix() {
        let text = format!("name:\n{}\n", forge_token());
        assert!(secret_kind(&text).is_some(), "{text:?}");
    }

    #[test]
    fn a_joined_triple_quote_opener_is_still_caught() {
        let value = literal();
        let text = format!("token = \"\"\"\\\n{value}\n\"\"\"\n");
        assert!(
            found_as_read(None, &text).is_some(),
            "{text:?} read as {:?}",
            found_as_read(None, &text)
        );
    }

    #[test]
    fn save_reads_the_prose_before_a_command_substitution_as_no_assignment() {
        // `leaks` never asks the assignment rule, so only save's `found_as_read` is under test.
        let text = "a tool keeps its token:\nTOKEN=$(tool config get token)\n";
        assert_eq!(found_as_read(None, text), None);
    }

    #[test]
    fn a_vault_reference_is_a_name_and_a_token_inside_one_is_not() {
        for named in [
            "token: vault:forge/gh",
            "token: \"vault:forge/gh\"",
            "token: 'charter secret get forge token'",
            // The name the command line ships as since RN-3.
            "token: 'purlis secret get forge token'",
            "token: op://plane/forge/token",
            "token: vault://plane/forge#token",
        ] {
            assert_eq!(secret_kind(named), None, "{named}");
        }
        for inlined in [
            // A live token in the slot a name belongs in — the accident the exemption must
            // not cover.
            "token: vault:forge/ghp_0123456789abcdef",
            "token: vault:forge/0123456789abcdef0123456789abcdef01234567",
            "token: vault://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbb#c",
        ] {
            assert_eq!(
                secret_kind(inlined),
                Some("credential assignment"),
                "{inlined}"
            );
        }
    }

    #[test]
    fn an_exempt_assignment_does_not_excuse_the_next_one() {
        // Python asks EVERY match, and `continue` is what makes that true. A port that
        // returned `None` on the first exempt match would pass every test above.
        let text = "token: vault:forge/gh\npassword: hunter2is\n";
        assert_eq!(secret_kind(text), Some("credential assignment"));
    }

    #[test]
    fn a_rejected_position_does_not_swallow_the_rest_of_its_line() {
        // The whole reason the lookahead was folded into the pattern rather than tested
        // afterwards. `token: x` fails the six-character rule; `password: hunter2s` on the
        // same line must still be found.
        assert_eq!(
            secret_kind("token: x  password: hunter2s"),
            Some("credential assignment")
        );
    }

    // ----------------------------------------------------------------------------------
    // the four character classes CPython and `regex` disagree about
    //
    // Every expectation below is the PYTHON charter's answer, taken by running
    // `charter.hooks._secret_kind` on the same literal. Two of them were misses here — a
    // line the Python charter refuses and charter-app allowed into a memory file — and two
    // were false refusals.
    // ----------------------------------------------------------------------------------

    #[test]
    fn a_combining_mark_before_the_keyword_does_not_hide_it() {
        // `regex`'s word character is UTS#18's and counts a mark, a variation selector and
        // ZWJ; CPython's does not, so the boundary Python sees in front of `token` was
        // missing here and the whole line passed. U+FE0F is the realistic one: it is the
        // second half of every emoji presentation sequence an agent types into a heading.
        for text in [
            "\u{301}token: hunter2is",
            "\u{200d}token: hunter2is",
            "\u{200c}token: hunter2is",
            "\u{26a0}\u{fe0f}token: hunter2is",
            // `Mc`, and `Other_Alphabetic`. This is the one row `char::is_alphanumeric`
            // still gets wrong — its `Alphabetic` half counts a mark with that property
            // and CPython's `isalnum` does not — so it is what holds the predicate to a
            // general-category test rather than to the convenient one.
            "\u{903}token: hunter2is",
        ] {
            assert_eq!(
                secret_kind(text),
                Some("credential assignment"),
                "{text:?} is a credential assignment to charter"
            );
        }
    }

    #[test]
    fn the_turkic_spellings_of_i_are_the_letter_i_here_as_they_are_to_python() {
        // CPython folds U+0130 and U+0131 to `i`; `regex`'s simple case folding does not,
        // so `apıkey: …` was not an api key here and is one to charter.
        for text in ["ap\u{131}key: hunter2is", "AP\u{130}KEY: hunter2is"] {
            assert_eq!(secret_kind(text), Some("credential assignment"), "{text:?}");
        }
        // And the two `regex` DOES fold, which are not a divergence and are pinned so a
        // narrower class cannot be substituted for `(?i)` without this going red.
        for text in ["\u{17f}ecret: hunter2is", "to\u{212a}en: hunter2is"] {
            assert_eq!(secret_kind(text), Some("credential assignment"), "{text:?}");
        }
    }

    #[test]
    fn the_four_separator_controls_are_blank_here_as_they_are_to_python() {
        // CPython's `\s` holds U+001C–U+001F and `regex`'s does not, so charter ate them as
        // whitespace and this module counted them toward its six non-blank characters —
        // refusing two lines charter allows.
        for text in ["token:\u{1c}\u{1c}\u{1c}\u{1c}ab", "token: ab\u{1c}cdefgh"] {
            assert_eq!(secret_kind(text), None, "{text:?}");
        }
    }

    #[test]
    fn a_vault_reference_with_a_separator_control_after_it_is_still_a_reference() {
        // `rstrip` takes the four; `trim_end` leaves them, so the value no longer matched
        // the reference pattern end to end and charter's own documented remedy was refused.
        assert_eq!(secret_kind("token: vault:forge/gh\u{1c}"), None);
        // And one that is NOT trailing still ends the reference, in both.
        assert_eq!(
            secret_kind("token: vault:forge/gh\u{1d}x"),
            Some("credential assignment")
        );
    }

    #[test]
    fn a_number_that_is_not_a_digit_is_a_word_character_here_as_it_is_to_python() {
        // `²`, `½` and `①` are `No`. CPython counts them as word characters, so there is no
        // boundary in front of `token` and no match; `char::is_alphanumeric` agrees with
        // CPython here only because `is_numeric` covers `No` — which is why the predicate
        // is a general-category test rather than an ad-hoc list.
        for text in [
            "\u{b2}token: hunter2is",
            "\u{bd}token: hunter2is",
            "\u{2460}token: hunter2is",
        ] {
            assert_eq!(secret_kind(text), None, "{text:?}");
        }
    }

    #[test]
    fn rejecting_a_position_does_not_step_over_a_real_assignment_later_on_the_line() {
        // The hazard the hand-written walk introduces, and the reason it resumes one
        // CHARACTER on rather than at the end of what the engine consumed. `xtoken:` is
        // rejected for its boundary; the `password:` after it is charter's answer.
        assert_eq!(
            secret_kind("xtoken: hunter2is  password: hunter2is"),
            Some("credential assignment")
        );
        // And the same with a multi-byte character at the rejected position, which is
        // where a byte-at-a-time resume would split a codepoint and panic.
        assert_eq!(
            secret_kind("\u{2460}token: hunter2is  password: hunter2is"),
            Some("credential assignment")
        );
    }

    #[test]
    fn the_first_rule_that_hits_names_the_kind_wherever_in_the_text_it_is() {
        // Python loops rules outside and matches inside, so a JWT at the end of a file still
        // outranks a credential assignment at the top.
        let text = "password: hunter2is\n\neyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0\n";
        assert_eq!(secret_kind(text), Some("JWT"));
    }
}

#[cfg(test)]
mod variable_name_tests {
    use super::{Found, found, kind_as_read, secret_kind};

    const ASSIGNMENT: Option<&str> = Some("credential assignment");

    #[test]
    fn a_value_that_only_names_a_variable_is_not_a_credential() {
        // What a persona's memory note said when its project could not be saved: which
        // variable carries which vault entry, in a `name = NAME` shape, and no credential.
        for text in [
            "token = VOLATICLOUD_MCP_TOKEN",
            "`token = VOLATICLOUD_MCP_TOKEN`",
            "- the client reads `secret = KEYCLOAK_CLIENT_SECRET`, from the vault",
            "password: KEYCLOAK_ADMIN_PASSWORD",
            "password = `KEYCLOAK_ADMIN_PASSWORD`.",
            "api_key = \"SEARCH_API_KEY\"",
            "apikey: 'OAUTH2_API_KEY',",
            "token: $FORGE_TOKEN",
            "token: ${FORGE_TOKEN}",
            "token = \"${S3_ACCESS_KEY}\";",
            "(token = DEPLOY_TOKEN)",
            "secret: DB_PASS",
            "passwd = LDAP_BIND_PASSWD\r",
        ] {
            assert_eq!(secret_kind(text), None, "{text}");
            assert_eq!(kind_as_read(None, text), None, "{text}");
            assert_eq!(found(text), None, "{text}");
        }
    }

    #[test]
    fn several_names_on_one_line_are_each_read_and_none_excuses_a_value_after_it() {
        let names = "`token = VOLATICLOUD_MCP_TOKEN`, `secret = KEYCLOAK_CLIENT_SECRET` and \
                     `password = KEYCLOAK_ADMIN_PASSWORD`";
        assert_eq!(secret_kind(names), None);
        // The name is let through and the line is read on from the end of it.
        let then_a_value = "token = DEPLOY_TOKEN, password = hunter2is";
        assert_eq!(secret_kind(then_a_value), ASSIGNMENT);
        let on_the_next_line = "token = DEPLOY_TOKEN\npassword: hunter2is\n";
        assert_eq!(
            found(on_the_next_line),
            Some(Found {
                kind: "credential assignment",
                line: 2
            })
        );
    }

    #[test]
    fn a_value_in_capitals_that_is_not_a_name_is_still_refused() {
        // Each sample is put together here, so no line of this file spells one whole.
        let upper_hex = "A1B2C3D4".repeat(5);
        let base32 = "JBSWY3DPEHPK3PXP".repeat(2);
        let digits_in_words = ["X7_Q2", "_K9", "_TOKEN", "_4410"].concat();
        let long_word = ["TOKEN_", &"Q".repeat(21)].concat();
        let too_long = ["A_TOKEN", &"_AB".repeat(20)].concat();
        for value in [
            // A run of capitals and digits, as an upper-case hex or base32 key is.
            upper_hex.as_str(),
            base32.as_str(),
            // Capitals and underscores with no word a credential's name carries.
            "SUMMER_2024",
            "CHANGE_ME_NOW",
            "HUNTER_TWO",
            // One word with a number after it.
            "TOKEN1234",
            // A word that is a number alone: a password in capitals, not a name.
            "ADMIN_PASS_2024",
            "PASSWORD_1",
            "SECRET_KEY_123",
            "ROOT_42_PASS",
            // Lower case anywhere, that is not a code identifier either (`deploy_token` is
            // one, and passes: `code_expression_tests`).
            "Deploy_Token",
            "DEPLOY_TOKEn",
            // Underscores that do not part words.
            "_DEPLOY_TOKEN",
            "DEPLOY_TOKEN_",
            "DEPLOY__TOKEN",
            // More digits than a name has, a word no name is as long as, and a name no
            // variable is as long as.
            digits_in_words.as_str(),
            long_word.as_str(),
            too_long.as_str(),
            // A name with something written straight after it is one value.
            "DEPLOY_TOKEN-x9f2k1",
            "DEPLOY_TOKEN/x9f2k1",
            "DEPLOY_TOKEN:x9f2k1",
            "DEPLOY_TOKEN=x9f2k1",
            "DEPLOY_TOKEN+x9f2k1",
            "DEPLOY_TOKEN.x9f2k1",
            "DEPLOY_TOKEN}",
            "${DEPLOY_TOKEN",
            "${DEPLOY_TOKEN:-x9f2k1}",
            "$$DEPLOY_TOKEN",
            "\"\"DEPLOY_TOKEN",
            // A name that is itself given a value.
            "DEPLOY_TOKEN = x9f2k1",
            "DEPLOY_TOKEN : x9f2k1",
        ] {
            for text in [
                format!("token = {value}"),
                format!("password: {value}"),
                format!("`secret = {value}`"),
            ] {
                assert_eq!(secret_kind(&text), ASSIGNMENT, "{text}");
            }
        }
    }

    #[test]
    fn a_name_with_what_reads_as_a_value_after_it_is_still_refused() {
        // Each sample is put together here, so no line of this file spells one whole.
        let letters = "q".repeat(24);
        let long = "z9".repeat(80);
        for after in [
            "hunter2is",
            "x9f2k1realvalue",
            letters.as_str(),
            long.as_str(),
        ] {
            for text in [
                format!("token = DEPLOY_TOKEN {after}"),
                format!("password: `ADMIN_PASSWORD` {after}"),
                format!("secret = \"CLIENT_SECRET\",\t{after} and more"),
            ] {
                assert_eq!(secret_kind(&text), ASSIGNMENT, "{text}");
            }
        }
        // Prose after a name is words, a short number, a date.
        for text in [
            "token = DEPLOY_TOKEN in vault devops, entry 12",
            "password: `ADMIN_PASSWORD` since 2026-10-13",
            "secret = CLIENT_SECRET (see the runbook)",
        ] {
            assert_eq!(secret_kind(text), None, "{text}");
        }
    }

    #[test]
    fn a_token_behind_its_issuers_prefix_is_never_read_as_a_name() {
        // A prefix an issuer writes in capitals is still one. The others are lower case, which
        // no name holds, so the variables a forge's own tools read are names.
        for value in ["AKIA_ACCESS_KEY", "ASIA_SESSION_TOKEN"] {
            let text = format!("token = {value}");
            assert_eq!(secret_kind(&text), ASSIGNMENT, "{text}");
        }
        for value in [
            "NPM_TOKEN",
            "HF_TOKEN",
            "GITHUB_TOKEN",
            "GH_ENTERPRISE_TOKEN",
        ] {
            let text = format!("token = {value}");
            assert_eq!(secret_kind(&text), None, "{text}");
        }
        // And the bare token rule still reads a real one wherever it stands.
        let real = ["token = DEPLOY_TOKEN and ghp", "_0123456789abcdefABCDEF"].concat();
        assert_eq!(secret_kind(&real), Some("a token by its forge's prefix"));
    }

    #[test]
    fn many_names_and_many_refused_starts_on_one_line_read_in_linear_time() {
        // Each name is read once and the line is read on from its end; each keyword that
        // starts inside a word is stepped over without reading the rest of the line.
        crate::lineartime::reads_in_linear_time(1 << 11, |names| {
            for text in [
                "token = DEPLOY_TOKEN, ".repeat(names),
                "token = `DEPLOY_TOKEN`      ".repeat(names),
                "xtoken: hunter2is ".repeat(names),
                "token = DEPLOY_TOKEN\n".repeat(names),
            ] {
                assert_eq!(secret_kind(&text), None);
            }
            let then_a_value = [
                "token = DEPLOY_TOKEN ".repeat(names).as_str(),
                "token: hunter2is",
            ]
            .concat();
            assert_eq!(secret_kind(&then_a_value), ASSIGNMENT);
        });
    }
}

/// The false positives ADR 0141 item 8 lets through, each beside a real secret of its shape that
/// is still caught (#10574). Every credential is put together here, so no line spells one.
#[cfg(test)]
mod narrowed_tests {
    use super::{found_as_read, kind_as_read, leaks, secret_kind, token_kind};

    const ASSIGNMENT: Option<&str> = Some("credential assignment");
    const FORGE: Option<&str> = Some("a token by its forge's prefix");
    const PEM: Option<&str> = Some("private key (PEM)");

    fn clean(text: &str) {
        assert_eq!(kind_as_read(None, text), None, "{text}");
        assert_eq!(found_as_read(None, text), None, "{text}");
    }

    fn header() -> String {
        ["-----BEGIN ", "PRIVATE KEY-----"].concat()
    }

    /// A line of base64 as a key holds one, made up.
    fn material() -> String {
        "MIIEvQIBADANBgkqhkiG9w0BAQEFAASC".repeat(2)
    }

    #[test]
    fn a_link_that_starts_with_sk_and_is_words_is_no_key() {
        for words in [
            "11-org-skill-trust-is-asked-once",
            "2-skills-studio-drafts",
            "w4-the-lockfile-names-its-source",
        ] {
            let slug = format!("sk-{words}");
            for text in [
                format!("- [Skills]({slug}.md) and more"),
                format!("see [[{slug}]]"),
            ] {
                clean(&text);
                assert_eq!(token_kind(&text), None, "{text}");
                assert!(leaks(&text).is_empty(), "{text}");
            }
        }
    }

    #[test]
    fn a_key_behind_sk_is_still_caught_in_every_format_its_issuers_write() {
        let mixed = "aB3dE5gH7kM9pQ2rS4tU";
        for body in [
            mixed.repeat(2),
            format!("proj-{}_{}-{}", mixed, mixed, mixed),
            format!("ant-api03-{mixed}-{mixed}_{mixed}AA"),
            format!("or-v1-{}", "3f9a0c7e".repeat(8)),
            "3f9a0c7e".repeat(4),
            // A UUID, whose hyphens part it as words are parted.
            ["lf-3f9a0c7e-1b2d-4e5f", "-8a9b-0c1d2e3f4a5b"].concat(),
            // Words in front of the run excuse nothing.
            format!("my-team-master-{mixed}"),
        ] {
            let text = format!("the deploy uses sk-{body} now");
            assert_eq!(secret_kind(&text), FORGE, "{text}");
            assert_eq!(token_kind(&text), FORGE, "{text}");
            assert!(!leaks(&text).is_empty(), "{text}");
        }
        // And a real one after a link on its line.
        let text = format!("sk-{} sk-{}", "11-org-skill-trust", mixed.repeat(2));
        assert_eq!(secret_kind(&text), FORGE);
        assert!(!leaks(&text).is_empty());
    }

    #[test]
    fn a_pem_header_quoted_in_prose_is_no_key() {
        let header = header();
        let end = header.replace("BEGIN", "END");
        for text in [
            format!("The scan looks for `{header}` in a staged file.\n"),
            format!("A file with {header} at its top\nis refused, whatever its name is.\n"),
            format!("{header}\n…\n{end}\n"),
            format!("{header}\n<your key>\n{end}\n"),
        ] {
            clean(&text);
            assert_eq!(token_kind(&text), None, "{text}");
        }
        assert!(leaks(&format!("looks for `{header}` in a file")).is_empty());
    }

    #[test]
    fn a_private_key_is_still_caught_however_it_is_written() {
        let (header, line) = (header(), material());
        for text in [
            format!("{header}\n{line}\n{line}\n"),
            format!("{header}\r\n{line}\r\n"),
            format!("key: |\n    {header}\n    {line}\n"),
            format!("> {header}\n> {line}\n"),
            format!("{{\"key\": \"{header}\\n{line}\\n\"}}"),
            format!("KEY='{header} {line}'"),
            format!("{header}\nProc-Type: 4,ENCRYPTED\nDEK-Info: AES-128-CBC,00\n\n{line}\n"),
            // A header in prose does not excuse the key under it.
            format!(
                "`{header}` is refused.\n\n{}\n{header}\n{line}\n",
                "x ".repeat(900)
            ),
        ] {
            assert_eq!(secret_kind(&text), PEM, "{text}");
            assert_eq!(token_kind(&text), PEM, "{text}");
        }
        // A scan that reads a line at a time sees the header alone, with nothing after it to say
        // it is prose.
        assert!(!leaks(&header).is_empty());
        assert_eq!(secret_kind(&format!("{header}\n")), PEM);
    }

    #[test]
    fn a_line_of_a_key_that_is_letters_alone_is_its_material_and_a_name_in_prose_is_not() {
        let letters = "MIIEvQIBADANBgkq".repeat(4);
        assert_eq!(secret_kind(&format!("{}\n{letters}\n", header())), PEM);
        let name = "thePrivateKeyHeaderIsRefused";
        clean(&format!("`{}` {name} by every scan.\n", header()));
    }

    #[test]
    fn a_word_a_colour_or_prose_after_a_token_or_secret_key_is_no_credential() {
        for text in [
            // Design tokens, as a minified bundle writes them.
            "{token:\"comment\",foreground:\"6272a4\"},{token:\"string.quoted\",x:1}",
            "[{token:\"color.background.brand\"},{token:'blue-500'}]",
            "{token:\"#ff00aa\",b:2}",
            "{token:\"var(--color-text)\"}",
            "{token:\"--color-text\"}",
            "token: primary",
            "token: Turquoise",
            // Prose.
            "token: rotated every week by the deploy job",
            "Secret: nobody outside the team knows, so ask first",
        ] {
            clean(text);
        }
    }

    #[test]
    fn a_value_after_a_token_or_secret_key_is_still_caught() {
        let app_password = ["abcd", "efgi", "ijkl", "mnop"].join("-");
        let letters = "qzxkvjwpqzxkvjwp";
        let mixed = "XkQlMnPrStVwYzAb";
        for value in [
            "\"hunter2is\"".to_owned(),
            "x9f2k1m7".to_owned(),
            "blue-501".to_owned(),
            "6272a4".to_owned(),
            app_password,
            letters.to_owned(),
            format!("\"{letters}\""),
            mixed.to_owned(),
            // A word with a value beside it.
            "\"comment\" + \"hunter2is\"".to_owned(),
            "rotated x9f2k1m7".to_owned(),
            "rotated last week to x9f2k1m7".to_owned(),
            "comment,x9f2k1m7".to_owned(),
        ] {
            for key in ["token", "secret"] {
                let text = format!("{key}: {value}");
                assert_eq!(secret_kind(&text), ASSIGNMENT, "{text}");
            }
        }
        // A word excuses nothing after it on its line.
        let text = "{token:\"comment\",password:\"hunter2is\"}";
        assert_eq!(secret_kind(text), ASSIGNMENT);
    }

    #[test]
    fn a_value_under_a_key_that_only_says_value_is_the_key_befores() {
        let random = ["x9f2", "k1m7Qz"].concat();
        let letters = "qzxkvjwpqzxkvjwp";
        for next in ["value", "val", "data", "content", "text", "Value"] {
            for text in [
                format!("token: \"none\", {next}: \"{random}\""),
                format!("{{token:\"none\",{next}:\"{letters}\"}}"),
                // In quotes, what is spelled like code is a value.
                format!("{{token:\"none\",{next}:\"theme.x9f2k1\"}}"),
                format!("token: 'none', '{next}': '{random}'"),
                format!("token = \"none\"; {next} = \"{random}\""),
                format!("secret: primary, {next}: {random}"),
                format!("password: \"********\", {next}: \"letmein\""),
                // Behind another such key that holds nothing.
                format!("token: \"none\", {next}: \"primary\", data: \"{random}\""),
            ] {
                assert_eq!(secret_kind(&text), ASSIGNMENT, "{text}");
            }
            for text in [
                format!("{{token:\"comment\",{next}:\"primary\"}}"),
                format!("{{token:\"comment\",{next}:\"#ff00aa\",x:1}}"),
                format!("{{token:\"comment\",{next}:\"42\"}},{{x:1}}"),
                format!("{{token:\"comment\",{next}:42,b:1234567}}"),
                format!("{{token:\"comment\",{next}:\"the colour of a comment\"}}"),
                format!("{{token:\"comment\",{next}:theme.colors.comment}}"),
                format!("password: \"********\", {next}: \"********\""),
            ] {
                clean(&text);
            }
        }
        // Another key's value is not the first one's.
        clean(&format!("{{token:\"none\",id:\"{random}\"}}"));
    }

    #[test]
    fn a_word_after_a_password_or_an_api_key_is_still_a_credential() {
        for key in ["password", "passwd", "api_key", "apikey"] {
            for value in [
                "letmein",
                "sunshine",
                "\"turquoise\"",
                "blue-500",
                "#ff00aa",
                // Words people leave in place of a password, and use as one.
                "changeme",
                "\"changeme\"",
                "**changeme**",
                "example",
                "[example]",
                "redacted",
                "Unverified",
            ] {
                let text = format!("{key}: {value}");
                assert_eq!(secret_kind(&text), ASSIGNMENT, "{text}");
            }
        }
    }

    #[test]
    fn markdown_punctuation_and_a_placeholder_are_no_credential_after_any_key() {
        // Both lines #3221 was refused for.
        clean("the scan's rules (AWS key, AgentMail key, `token:`/`password=` assignment)");
        clean("Default VNC password: **UNVERIFIED**.");
        for key in ["password", "token", "secret", "api_key"] {
            for value in [
                "**UNVERIFIED**",
                "REDACTED",
                "[REDACTED]",
                "<your password>",
                "<password>",
                "xxxxxxxx",
                "\"XXXXXXXX\"",
                "{{ password }}",
                "\"{{ password }}\"",
                "********",
                "\"********\"",
                "……………………",
                "$PGPASS",
                "${VAULT_VALUE}",
            ] {
                clean(&format!("{key}: {value}"));
                clean(&format!("{key}={value}"));
            }
            clean(&format!("the `{key}:`/`x` shape"));
        }
    }

    #[test]
    fn after_a_password_a_dollar_word_and_a_value_beside_a_placeholder_are_caught() {
        let random = ["x9f2", "k1m7Qz"].concat();
        // The key is bare in each: the rule reads no key written in quotes.
        for text in [
            "password: '$UMMER24'".to_owned(),
            "password: **$UMMER24**".to_owned(),
            format!("password: \"REDACTED\", \"actual\": \"{random}\""),
            format!("{{password:\"********\",actual:\"{random}\"}}"),
        ] {
            assert_eq!(secret_kind(&text), ASSIGNMENT, "{text}");
        }
        for text in [
            "password: '$DB_PASSWORD'",
            "password: '${VAULT_VALUE}'",
            "{password:\"********\",port:8080,user:\"admin\"}",
        ] {
            clean(text);
        }
    }

    #[test]
    fn a_date_beside_a_masked_password_is_no_value_and_an_api_key_may_name_a_variable() {
        for beside in [
            "2026-12-28",
            "2026-12-28T10:00:00Z",
            "2026-12-28T10:00:00.123+04:00",
            "20261228T100000Z",
        ] {
            clean(&format!("{{password:\"********\",created:\"{beside}\"}}"));
        }
        clean("api_key: $MY_THING");
        clean("apikey: '$MY_THING'");
        let random = ["x9f2", "k1m7Qz"].concat();
        for beside in [
            // As long as a date, and none.
            "2026-99-28T10".to_owned(),
            format!("2026-12-28T{random}"),
            format!("2026-12-28T10\",actual:\"{random}"),
        ] {
            let text = format!("{{password:\"********\",created:\"{beside}\"}}");
            assert_eq!(secret_kind(&text), ASSIGNMENT, "{text}");
        }
        assert_eq!(secret_kind("passwd: '$UMMER24'"), ASSIGNMENT);
    }

    #[test]
    fn a_value_in_markdown_or_beside_a_placeholder_is_still_caught() {
        for value in [
            "**hunter2is**",
            "`hunter2is`",
            "<hunter2is>",
            "***hunter2is",
            "REDACTED hunter2is",
            "example hunter2is",
            "changeme2026",
            "xxxxhunter2is",
            "example-x9f2k1",
            "$ecret2is",
            "$UMMER2024",
            "${VAULT_VALUE:-hunter2is}",
        ] {
            for key in ["password", "token"] {
                let text = format!("{key}: {value}");
                assert_eq!(secret_kind(&text), ASSIGNMENT, "{text}");
            }
        }
        assert_eq!(secret_kind("password: REDACTED letmein"), ASSIGNMENT);
        assert_eq!(secret_kind("`token:`x9f2k1m7"), ASSIGNMENT);
        assert_eq!(secret_kind("`token:`/x9f2k1m7"), ASSIGNMENT);
    }

    #[test]
    fn what_a_save_lets_through_is_still_hidden_where_a_text_is_only_hidden() {
        for text in [
            "token: primary".to_owned(),
            "password: xxxxxxxx".to_owned(),
            "Default VNC password: **UNVERIFIED**.".to_owned(),
            ["sk", "-11-org-skill-trust-is-asked-once"].concat(),
            format!("looks for `{}` in a file", header()),
        ] {
            assert_eq!(kind_as_read(None, &text), None, "{text}");
            assert!(super::kind_to_hide(&text).is_some(), "{text}");
        }
        assert_eq!(super::kind_to_hide("nothing here"), None);
    }

    #[test]
    fn many_words_and_placeholders_on_one_line_read_in_linear_time() {
        crate::lineartime::reads_in_linear_time(1 << 11, |n| {
            for text in [
                "{token:\"comment\",x:1},".repeat(n),
                format!("token:\"comment\"{}", ",value:\"primary\"".repeat(n)),
                "token:\"comment\",value:\"primary\",".repeat(n),
                "token: rotated weekly ".repeat(n),
                "password: **REDACTED**, ".repeat(n),
                ["sk", "-11-org-skill-trust-is-asked "].concat().repeat(n),
            ] {
                assert_eq!(secret_kind(&text), None);
            }
            let headers = format!("`{}` is prose\n", header()).repeat(n);
            assert_eq!(secret_kind(&headers), None);
        });
    }
}

#[cfg(test)]
mod code_expression_tests {
    use super::{found, kind_as_read, secret_kind};

    const ASSIGNMENT: Option<&str> = Some("credential assignment");

    #[test]
    fn a_value_that_is_a_code_expression_is_not_a_credential() {
        // What a script or a patch assigns to a credential's name: where the value comes from,
        // and no value. It must match its source byte for byte, so rewording is no remedy
        // (#6292).
        for text in [
            // Rust.
            "let token = std::env::var(\"GITHUB_TOKEN\")?;",
            "let password = rpassword::read_password()?;",
            "let secret = config.secret.clone();",
            "let api_key = env::var(\"OPENAI_API_KEY\").unwrap_or_default();",
            "let token = fetch_token(&client, scope).await?;",
            "Client { token: &cfg.token, user }",
            "let secret = format!(\"{}:{}\", user, pass);",
            // Python.
            "api_key = os.environ[\"OPENAI_API_KEY\"]",
            "token = os.getenv(\"GITHUB_TOKEN\")",
            "password = getpass.getpass(\"Password: \")",
            "secret = settings.SECRET_KEY",
            "self.token = token_from(request.headers)",
            "token = access_token",
            "password = os.environ.get(\"DB_PASSWORD\") or default_password",
            // JavaScript and TypeScript.
            "const token = process.env.GITHUB_TOKEN;",
            "const apiKey = await getApiKey(user.id);",
            "this.password = options.password ?? defaults.password;",
            "const secret = new TextEncoder().encode(raw);",
            "{ token: accessToken, secret: clientSecret }",
            "const token = req.headers?.authorization!;",
            // Shell.
            "TOKEN=$(gh auth token)",
            "TOKEN=\"$(security find-generic-password -s forge -w)\"",
            "token=$github_token",
            "password=\"${db_password}\"",
            // PHP's member arrow.
            "$password = $request->input('password');",
            // Code in a sentence.
            "the client reads `token = vault.read(\"forge\")` at start",
        ] {
            assert_eq!(secret_kind(text), None, "{text}");
            assert_eq!(kind_as_read(None, text), None, "{text}");
            assert_eq!(found(text), None, "{text}");
        }
    }

    #[test]
    fn a_literal_beside_or_inside_code_is_still_refused() {
        // Each sample is put together here, so no line of this file spells one whole.
        let hex = "9f86d081884c7d65".repeat(2);
        let letters = "xKqLmNpRsTvWyZaB".repeat(2);
        let base64 = ["dGhpcyBpcyBub3Qg", "YSByZWFsIGtleQ"].concat();
        for value in [
            // A quoted literal is a value, whatever is round it.
            "\"hunter2is\"".to_owned(),
            // A bare word that no identifier reads as: a letter and a digit between letters,
            // a run of hex, a long run of letters, base64.
            "hunter2is".to_owned(),
            hex.clone(),
            letters.clone(),
            base64.clone(),
            // A literal as a call's argument or a path's segment.
            format!("hash(\"{hex}\")"),
            format!("Secret::new(\"{base64}\")"),
            "decrypt(\"hunter2is\")".to_owned(),
            format!("$(echo {hex})"),
            "cfg.x9f2k1q".to_owned(),
            format!("keys.{letters}"),
            // A literal for a fallback.
            "os.getenv(\"DB_PASSWORD\") or \"changeme\"".to_owned(),
            "process.env.TOKEN || 'hunter2is'".to_owned(),
            "options.password ?? \"letmein\"".to_owned(),
            // A call with what reads as a value straight after it on the line.
            "get_token() hunter2is".to_owned(),
            // A shell expansion with a default, which may be the value.
            "${db_password:-hunter2is}".to_owned(),
            // An identifier behind an issuer's prefix is a token, not code.
            "hf_abcdefgh".to_owned(),
            "npm_session_token".to_owned(),
        ] {
            for text in [
                format!("token = {value}"),
                format!("let password = {value};"),
                format!("`secret: {value}`"),
            ] {
                assert_eq!(secret_kind(&text), ASSIGNMENT, "{text}");
                assert_eq!(kind_as_read(None, &text), ASSIGNMENT, "{text}");
            }
        }
    }

    #[test]
    fn a_token_by_its_shape_is_refused_wherever_code_puts_it() {
        let gh = ["ghp", "_0123456789abcdefABCDEF0123456789abcd"].concat();
        let openai = ["sk-", "proj-", &"Ab3xQ9".repeat(8)].concat();
        let aws = ["AKIA", "IOSFODNN7EXAMPLE"].concat();
        for text in [
            format!("let token = Token::new(\"{gh}\");"),
            format!("api_key = os.environ.get(\"OPENAI_API_KEY\", \"{openai}\")"),
            format!("const secret = config.secret || \"{aws}\";"),
            format!("token = {gh}"),
        ] {
            assert!(secret_kind(&text).is_some(), "{text}");
            assert!(kind_as_read(None, &text).is_some(), "{text}");
        }
    }

    #[test]
    fn each_bound_of_code_holds_at_its_edge() {
        // Each limit, just inside and just outside, so moving one is seen.
        let unparted = |n: usize| ["cfg.a", &"b".repeat(n - 1)].concat();
        for (value, refused) in [
            // Trailing digits of a word: three, then four.
            ("cfg.sha256", false),
            ("cfg.build1234", true),
            // Digits of a segment: four, then five.
            ("cfg.v12_s34", false),
            ("cfg.v12_s34_x5", true),
            // A segment with no underscore: twenty-three characters, then twenty-four.
            (unparted(23).as_str(), false),
            (unparted(24).as_str(), true),
            // A quoted fallback: five non-blank characters, then six.
            ("cfg.token or \"abcde\"", false),
            ("cfg.token or \"abcdef\"", true),
            // Marks after the expression: four, then five.
            ("cfg.token)]};", false),
            ("cfg.token)]};,", true),
            // A number alone is code; a bare identifier needs a sign of it.
            ("get_token(30, 42)", false),
            ("tokenValue", false),
            ("Token_Value", true),
            ("token_Value", true),
            ("token__value", true),
        ] {
            let text = format!("token = {value}");
            let expected = if refused { ASSIGNMENT } else { None };
            assert_eq!(secret_kind(&text), expected, "{text}");
        }
    }

    #[test]
    fn code_excuses_nothing_after_it_on_its_line() {
        let then_a_value = "token = os.getenv(\"GITHUB_TOKEN\"), password = hunter2is";
        assert_eq!(secret_kind(then_a_value), ASSIGNMENT);
        let on_the_next_line = "token = cfg.token\npassword: hunter2is\n";
        assert_eq!(found(on_the_next_line).map(|f| f.line), Some(2));
    }

    #[test]
    fn many_code_values_on_one_line_read_in_linear_time() {
        crate::lineartime::reads_in_linear_time(1 << 11, |values| {
            for text in [
                "token = cfg.token, ".repeat(values),
                "token = env::var(\"GITHUB_TOKEN\")?; ".repeat(values),
                "token=$(gh auth token) ".repeat(values),
            ] {
                assert_eq!(secret_kind(&text), None);
            }
            let then_a_value = [
                "token = cfg.token ".repeat(values).as_str(),
                "token: hunter2is",
            ]
            .concat();
            assert_eq!(secret_kind(&then_a_value), ASSIGNMENT);
        });
    }
}

#[cfg(test)]
mod token_tests {
    use super::token_kind;

    #[test]
    fn a_token_or_a_private_key_is_named_and_ordinary_code_is_not() {
        let key = [
            "-----BEGIN OPENSSH ",
            "PRIVATE KEY-----\n",
            &"MIIEvQIBADANBgkq".repeat(4),
        ]
        .concat();
        assert_eq!(token_kind(&key), Some("private key (PEM)"));
        let gh = ["let t = \"ghp", "_0123456789abcdefABCDEF\";"].concat();
        assert_eq!(token_kind(&gh), Some("a token by its forge's prefix"));
        for code in [
            "struct Login { password: String, token: Option<String> }",
            "let key = \"sk-short\";",
            "fn mask_ghp_prefix() {}",
            "api_key = os.environ['API_KEY']",
        ] {
            assert_eq!(token_kind(code), None, "{code}");
        }
    }
}

#[cfg(test)]
mod found_tests {
    use super::{Found, found};

    #[test]
    fn a_bare_token_in_prose_is_found_by_its_prefix() {
        let text = [
            "# notes\n\nthe deploy uses ghp",
            "_0123456789abcdefABCDEF now\n",
        ]
        .concat();
        assert_eq!(
            found(&text),
            Some(Found {
                kind: "a token by its forge's prefix",
                line: 3
            })
        );
    }

    #[test]
    fn the_line_is_where_the_value_starts_even_at_the_start_of_a_line() {
        // The token rule's leading class consumes the newline before a token that opens its
        // line; the line named is the token's, not the one above it.
        let text = ["one\ntwo\nglpat", "-0123456789abcdefABCD\n"].concat();
        assert_eq!(found(&text).map(|f| f.line), Some(3));
        let text = "one\n\n\npassword: hunter2is\n";
        assert_eq!(
            found(text),
            Some(Found {
                kind: "credential assignment",
                line: 4
            })
        );
        let key = ["a\n-----BEGIN RSA ", "PRIVATE KEY-----\n"].concat();
        assert_eq!(found(&key).map(|f| f.line), Some(2));
    }

    #[test]
    fn the_broad_rules_are_asked_first_and_their_kind_is_the_one_named() {
        // `secret_kind`'s answer wins where it has one, so a file both rules match is named
        // the way every other refusal names it.
        let text = ["token: ghp", "_0123456789abcdefABCDEF\n"].concat();
        assert_eq!(found(&text).map(|f| f.kind), Some("credential assignment"));
    }

    #[test]
    fn ordinary_text_and_a_vault_reference_are_not_found() {
        for text in [
            "a note about the deploy token, without one",
            "token: vault:forge/gh",
            "fn mask_ghp_prefix() {}",
            "",
        ] {
            assert_eq!(found(text), None, "{text}");
        }
    }
}

#[cfg(test)]
mod leak_tests {
    use super::{leaks, masked};

    /// Each line's kinds, in the order they sit on the line.
    fn kinds(line: &str) -> Vec<&'static str> {
        leaks(line).into_iter().map(|leak| leak.kind).collect()
    }

    #[test]
    fn a_key_and_an_email_on_an_added_line_are_each_named_with_where_they_are() {
        let line = [
            "let k = \"ghp",
            "_0123456789abcdefABCDEF\"; // ada@lovelace.dev",
        ]
        .concat();
        let found = leaks(&line);
        assert_eq!(
            found.iter().map(|l| l.kind).collect::<Vec<_>>(),
            vec!["a token by its forge's prefix", "an email address"]
        );
        assert_eq!(
            &line[found[0].span.clone()],
            ["ghp", "_0123456789abcdefABCDEF"].concat()
        );
        assert_eq!(&line[found[1].span.clone()], "ada@lovelace.dev");
    }

    #[test]
    fn the_gitleaks_shapes_a_forge_prefix_does_not_cover_are_found() {
        for (line, kind) in [
            (
                [
                    "https://hooks.slack.com/services/T0000000",
                    "0/B00000000/XXXXXXXXXXXXXXXXXXXXXXXX",
                ]
                .concat(),
                "Slack webhook",
            ),
            (
                [
                    "SG.abcdefghijklmnopqrstuv",
                    ".abcdefghijklmnopqrstuvwxyz0123456789ABCDEFG",
                ]
                .concat(),
                "SendGrid key",
            ),
            (["dop_v1_", &"a1".repeat(32)].concat(), "DigitalOcean token"),
            (["shpat_", &"a1".repeat(16)].concat(), "Shopify token"),
            (["lin_api_", &"A".repeat(40)].concat(), "Linear key"),
            (
                ["PMAK-", &"a".repeat(24), "-", &"b".repeat(34)].concat(),
                "Postman key",
            ),
            (
                ["-----BEGIN RSA ", "PRIVATE KEY-----"].concat(),
                "private key (PEM)",
            ),
            (["AKIA", "IOSFODNN7EXAMPLE"].concat(), "AWS access key"),
        ] {
            assert_eq!(kinds(&line), vec![kind], "{line}");
        }
    }

    #[test]
    fn every_leak_names_the_rule_an_allowlist_entry_would_name() {
        let line = [
            "let k = \"ghp",
            "_0123456789abcdefABCDEF\"; // ada@lovelace.dev",
        ]
        .concat();
        let rules: Vec<&str> = leaks(&line).into_iter().map(|l| l.rule).collect();
        assert_eq!(rules, ["forge-token", "email"]);
        let ids: Vec<&str> = super::leak_rules().iter().map(|(id, _)| *id).collect();
        assert_eq!(ids.len(), 79);
        let mut unique = ids.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(ids.len(), unique.len(), "every rule id is its own");
    }

    #[test]
    fn a_card_number_is_found_only_when_it_passes_luhn() {
        assert_eq!(kinds("card 4111 1111 1111 1111 ok"), vec!["a card number"]);
        assert_eq!(kinds("card 5500-0000-0000-0004"), vec!["a card number"]);
        assert_eq!(kinds("card 4111 1111 1111 1112"), Vec::<&str>::new());
        // A timestamp or an id is digits and nothing else.
        assert_eq!(
            kinds("at 1727712000123 ms, id 9876543210123456"),
            Vec::<&str>::new()
        );
    }

    /// The rules `line` trips.
    fn rules(line: &str) -> Vec<&'static str> {
        leaks(line).into_iter().map(|l| l.rule).collect()
    }

    #[test]
    fn issue_numbers_versions_and_costs_purlis_writes_are_not_cards_or_aadhaar_numbers() {
        // Each text #5822 measured a plane save refused on, split so this file trips no scan.
        for line in [
            // A branch folder's name holding a PR list, in a session record and its index.
            ["branch folder signing-5239", "-5241-5243-5245, now landed"].concat(),
            [
                "- 2026-11-08 · [signing](20261108-signing-5239",
                "-5241-5243-5245.md)",
            ]
            .concat(),
            // A session index line whose file name holds `#4127 (1.54), #4125 (1.55), #4144`.
            [
                "- [R6b landed: #4127 (1.54), #4125 (1.55), #4144 (1.56)]",
                "(20261031-025422-r6b-protocol-chain-landed-4127-1-54",
                "-4125-1-55-41.md)",
            ]
            .concat(),
            // `#4956, #5059, #3260` in a session's file name.
            [
                "- [M66.1 CI and tools: #4956, #5059, #3260 in PR #5783]",
                "(20261108-101923-m66-1-ci-and-tools-4956",
                "-5059-3260-in-pr-5783.md)",
            ]
            .concat(),
            // A grade's cost, a float's fraction.
            [r#"{"cost_usd":1.5515"#, r#"847999999999,"turns":3}"#].concat(),
        ] {
            assert_eq!(rules(&line), Vec::<&str>::new(), "{line}");
        }
    }

    #[test]
    fn a_number_list_after_a_hash_and_a_decimal_are_not_cards() {
        for line in [
            // Luhn-valid digits, so only where they stand keeps them from being a card.
            ["landing #4111 1111 ", "1111 1111 in order"].concat(),
            ["cost 41111111", "11111111.25 tokens"].concat(),
            ["ratio 0.41111111", "11111111"].concat(),
            ["piece-4111-1111-", "1111-1111"].concat(),
            ["a-2341 2341 ", "2346-b"].concat(),
            ["(2341-2341-", "2346-rc)"].concat(),
        ] {
            assert_eq!(rules(&line), Vec::<&str>::new(), "{line}");
        }
    }

    #[test]
    fn a_card_or_aadhaar_number_written_for_a_person_is_still_found() {
        for (line, rule) in [
            (["card 4111 1111 ", "1111 1111"].concat(), "card-number"),
            (["card: 4111-1111-", "1111-1111."].concat(), "card-number"),
            (["(4111", "111111111111)"].concat(), "card-number"),
            (
                ["paid with 5500 0000 ", "0000 0004, thanks"].concat(),
                "card-number",
            ),
            (["\"4111", "111111111111\","].concat(), "card-number"),
            (["amex 3782 822463 ", "10005"].concat(), "card-number"),
            (["- 4111 1111 ", "1111 1111"].concat(), "card-number"),
            (["id 2341 2341 ", "2346 on file"].concat(), "in-aadhaar"),
            (["id: 2341-2341-", "2346."].concat(), "in-aadhaar"),
            // The named form keeps reading a number written right after its name.
            (["aadhaar-2341", "23412346"].concat(), "in-aadhaar"),
            (["Aadhaar no. 2341", "23412346"].concat(), "in-aadhaar"),
        ] {
            assert_eq!(rules(&line), vec![rule], "{line}");
        }
    }

    #[test]
    fn a_social_security_number_is_found_and_an_impossible_one_is_not() {
        assert_eq!(kinds("ssn: 123-45-6789"), vec!["an ID number (US SSN)"]);
        for line in [
            "000-12-3456",
            "666-12-3456",
            "900-12-3456",
            "123-00-4567",
            "123-45-0000",
        ] {
            assert_eq!(kinds(line), Vec::<&str>::new(), "{line}");
        }
    }

    #[test]
    fn a_real_domain_is_still_an_email_even_beside_a_placeholder() {
        assert_eq!(
            kinds("a@example.com and ada@lovelace.dev"),
            vec!["an email address"]
        );
        assert_eq!(kinds("ada@2x.dev"), vec!["an email address"]);
    }

    #[test]
    fn a_placeholder_or_noreply_address_is_not_somebodys_email() {
        for line in [
            "user@example.com",
            "a@b.example.org",
            "x@service.test",
            "x@host.invalid",
            "root@localhost",
            "noreply@anthropic.com",
            "no-reply@github.com",
            "1234+someone@users.noreply.github.com",
            "logo@2x.png",
            "<img src=\"icon@3x.webp\">",
            "hero@1.5x.jpg",
            "admin@localhost.localdomain",
            "svc@db.internal",
            "me@printer.local",
            "x@y.test",
            "x@docs.example",
            "x@nowhere.invalid",
        ] {
            assert_eq!(kinds(line), Vec::<&str>::new(), "{line}");
        }
    }

    #[test]
    fn ordinary_code_is_not_a_leak() {
        for line in [
            "struct Login { password: String, token: Option<String> }",
            "api_key = os.environ['API_KEY']",
            "let version = \"1.2.3-4\";",
            "@media (max-width: 600px) {",
            "import foo from '@scope/pkg@1.2.3';",
            "git clone git@github.com:acme/app.git",
        ] {
            assert_eq!(kinds(line), Vec::<&str>::new(), "{line}");
        }
    }

    #[test]
    fn a_masked_value_keeps_a_short_head_and_hides_the_rest() {
        assert_eq!(masked("ada@lovelace.dev"), "ad**************");
        assert_eq!(
            masked(&["ghp", "_0123456789abcdefABCDEF"].concat()),
            "ghp_**********************"
        );
        assert_eq!(masked("abc"), "***");
        // A long value keeps its head and says how long it was rather than drawing every star.
        let long = "x".repeat(200);
        assert_eq!(
            masked(&long),
            format!("xxxx{}… (200 characters)", "*".repeat(28))
        );
    }
}

#[cfg(test)]
mod joined_tests {
    use super::{Leak, joined};

    fn hit(kind: &'static str, span: std::ops::Range<usize>) -> Leak {
        Leak {
            rule: kind,
            kind,
            span,
        }
    }

    #[test]
    fn overlapping_hits_join_into_one_span_that_covers_both() {
        // The earlier hit is shorter than the later one it overlaps: `leaks` keeps only the
        // first, and its tail, 10..14, would go unmasked.
        let spans = joined(vec![
            hit("b", 6..14),
            hit("a", 2..10),
            hit("c", 20..25),
            hit("d", 25..30),
        ]);

        assert_eq!(spans, [(2..14, "a"), (20..25, "c"), (25..30, "d")]);
    }
}

#[cfg(test)]
mod documented_token_tests {
    use super::{found, leaks, secret_kind, token_kind};

    /// A made-up token body: `n` characters of the token alphabet, built here so no
    /// token-shaped literal sits in the source.
    fn fake_body(n: usize) -> String {
        "Ab1".chars().cycle().take(n).collect()
    }

    /// Every documented token format a bare token is recognised by, each as one made-up token.
    fn documented_tokens() -> Vec<String> {
        let classic = fake_body(36);
        let mut tokens: Vec<String> = ["ghp_", "gho_", "ghu_", "ghs_", "ghr_"]
            .iter()
            .map(|prefix| [prefix, classic.as_str()].concat())
            .collect();
        tokens.push(["github_pat_", &fake_body(22), "_", &fake_body(59)].concat());
        tokens.extend(
            [
                "glpat-", "gloas-", "gldt-", "glrt-", "glrtr-", "glcbt-", "glptt-", "glft-",
                "glimt-", "glagent-", "glwt-", "glsoat-", "glffct-",
            ]
            .iter()
            .map(|prefix| [prefix, fake_body(20).as_str()].concat()),
        );
        tokens.push(["xapp-1-", &fake_body(40)].concat());
        tokens.push(["xwfp-", &fake_body(40)].concat());
        tokens.push(["npm_", &fake_body(36)].concat());
        tokens
    }

    /// npm's and pnpm's own settings, spelled as npm reads them from the environment, are
    /// names and not npm tokens: a token's body is letters and digits only (#1364). Built in
    /// halves, so the line that adds them is not refused by a scanner from before the fix.
    #[test]
    fn npms_own_setting_names_are_not_an_npm_token() {
        for name in [
            ["npm", "_config_store_dir"].concat(),
            ["npm", "_config_cache_dir"].concat(),
            ["npm", "_config_registry"].concat(),
            ["npm", "_package_json"].concat(),
        ] {
            for text in [
                name.clone(),
                format!("export {name}=/Users/Shared/pnpm-store"),
                format!("vars: &[\"pnpm_config_store_dir\", \"{name}\"],"),
            ] {
                assert_eq!(secret_kind(&text), None, "{text}");
                assert_eq!(token_kind(&text), None, "{text}");
                assert!(leaks(&text).is_empty(), "{text}");
            }
        }
    }

    #[test]
    fn an_npm_token_beside_its_setting_name_is_still_found() {
        let token = ["npm_", &fake_body(36)].concat();
        let line = format!("{}={token}", ["npm", "_config__authToken"].concat());
        assert_eq!(token_kind(&line), Some("a token by its forge's prefix"));
        let at = line.find('=').expect("the line has an equals sign") + 1;
        let forge: Vec<_> = leaks(&line)
            .into_iter()
            .filter(|leak| leak.rule == "forge-token")
            .map(|leak| leak.span)
            .collect();
        assert_eq!(forge, vec![at..line.len()], "the token, and not the name");
    }

    #[test]
    fn a_bare_token_of_every_documented_format_is_a_secret_to_every_guard() {
        for token in documented_tokens() {
            let line = format!("the deploy uses {token} now");
            let head: String = token.chars().take(8).collect();
            assert_eq!(
                secret_kind(&line),
                Some("a token by its forge's prefix"),
                "{head}…"
            );
            assert!(token_kind(&line).is_some(), "{head}…");
            assert!(found(&line).is_some(), "{head}…");
            assert!(!leaks(&line).is_empty(), "{head}…");
        }
    }

    #[test]
    fn a_bare_token_in_a_settings_document_is_a_secret() {
        let token = ["glpat-", &fake_body(20)].concat();
        let text = format!("{{\n  \"remote\": \"{token}\"\n}}");
        assert_eq!(secret_kind(&text), Some("a token by its forge's prefix"));
    }

    #[test]
    fn a_name_that_only_starts_like_a_token_is_not_a_secret() {
        for text in [
            "git switch ghp-fix",
            "ghp_fix",
            "the glpat- prefix",
            "gldt-docs",
            "github_pat_ is a prefix",
            "xapp-short",
            "token",
            "a note about forge tokens",
            "fn read_ghp_token_from_env() {}",
        ] {
            assert_eq!(secret_kind(text), None, "{text}");
            assert_eq!(token_kind(text), None, "{text}");
        }
    }
}

#[cfg(test)]
mod parsed_tests {
    use super::*;

    /// Each shape the settings editors refuse as they read the document — a character written
    /// as an escape — is found the same way in a file of that form.
    #[test]
    fn a_secret_spelled_with_escapes_is_found_as_the_document_reads_it() {
        for (form, text, kind) in [
            (
                Structured::Json,
                r#"{"description": "\u0041KIAIOSFODNN7EXAMPLE"}"#,
                "AWS access key",
            ),
            (
                Structured::Json,
                r#"{"description": "AKIAIOSF\u004fDNN7EXAMPLE"}"#,
                "AWS access key",
            ),
            (
                Structured::Json,
                r#"{"note": "\u0067hp_0123456789abcdefABCDEFghij"}"#,
                "a token by its forge's prefix",
            ),
            (
                Structured::Json,
                r#"{"\u0041KIAIOSFODNN7EXAMPLE": true}"#,
                "AWS access key",
            ),
            (
                Structured::Toml,
                "[workspace]\ndefault = \"\\u0041KIAIOSFODNN7EXAMPLE\"\n",
                "AWS access key",
            ),
            (
                Structured::Toml,
                "[workspace]\ndefault = \"AKIA\\U00000049OSFODNN7EXAMPLE\"\n",
                "AWS access key",
            ),
            (
                Structured::Toml,
                "[extensions.stats.settings]\n\"pass\\u0077ord\" = \"hunter2hunter2\"\n",
                "credential assignment",
            ),
        ] {
            assert_eq!(
                secret_kind(text),
                None,
                "{text}: the raw scan already saw it"
            );
            assert_eq!(parsed_kind(form, text), Some(kind), "{text}");
        }
    }

    /// An escaped control character in front of a credential (D-1295-6): written out again,
    /// the escape stays two characters (`\n`, `\t`), and the letter after its backslash hides
    /// the token's start from the rules that need a boundary there. Each string is asked on
    /// its own as well, where the control character is what it is.
    #[test]
    fn an_escaped_control_character_before_a_credential_does_not_hide_it() {
        let token = ["ghp", "_0123456789abcdefABCDEFghij"].concat();
        let aws = "AKIAIOSFODNN7EXAMPLE";
        for escape in ["\\n", "\\t"] {
            for (form, text, kind) in [
                (
                    Structured::Json,
                    format!(r#"{{"note": "the deploy{escape}{token}"}}"#),
                    "a token by its forge's prefix",
                ),
                (
                    Structured::Json,
                    format!(r#"{{"note": "the deploy{escape}{aws}"}}"#),
                    "AWS access key",
                ),
                (
                    Structured::Json,
                    format!(r#"{{"the deploy{escape}{token}": 1}}"#),
                    "a token by its forge's prefix",
                ),
                (
                    Structured::Toml,
                    format!("[deploy]\nnote = \"the deploy{escape}{token}\"\n"),
                    "a token by its forge's prefix",
                ),
                (
                    Structured::Toml,
                    format!("[deploy]\nnote = \"the deploy{escape}{aws}\"\n"),
                    "AWS access key",
                ),
                (
                    Structured::Toml,
                    format!("[deploy]\nnotes = [\"one\", \"the deploy{escape}{token}\"]\n"),
                    "a token by its forge's prefix",
                ),
            ] {
                assert_eq!(parsed_kind(form, &text), Some(kind), "{text}");
            }
        }
    }

    #[test]
    fn a_key_and_its_value_are_still_read_together() {
        // The whole document is still asked: `"password": "…"` in JSON is no assignment, but
        // TOML writes `password = "…"`, and neither string alone is a secret.
        assert_eq!(
            parsed_kind(
                Structured::Toml,
                "[x]\n\"pass\\u0077ord\" = \"hunter2hunter2\"\n"
            ),
            Some("credential assignment")
        );
        assert_eq!(secret_kind("password"), None);
        assert_eq!(secret_kind("hunter2hunter2"), None);
    }

    #[test]
    fn a_document_with_no_secret_or_that_does_not_parse_answers_none() {
        for (form, text) in [
            (Structured::Json, r#"{"name": "alpha", "repos": []}"#),
            (Structured::Json, r#"{"name": "\u0041lpha"}"#),
            (Structured::Toml, "[plane]\nname = \"fixture\"\n"),
            (
                Structured::Json,
                "{\"name\": \"\\u0041KIAIOSFODNN7EXAMPLE\"",
            ),
            (
                Structured::Toml,
                "[plane\ndefault = \"\\u0041KIAIOSFODNN7EXAMPLE\"\n",
            ),
        ] {
            assert_eq!(parsed_kind(form, text), None, "{text}");
        }
    }

    #[test]
    fn only_a_json_or_toml_name_is_read_as_a_document() {
        for (path, form) in [
            ("charter.toml", Some(Structured::Toml)),
            ("purlis.toml", Some(Structured::Toml)),
            ("workspaces/alpha/workspace.json", Some(Structured::Json)),
            ("personas/devops/SETTINGS.JSON", Some(Structured::Json)),
            ("personas/steward/memory/note.md", None),
            ("workspaces/alpha/todos/0001.json.md", None),
            ("workspaces/alpha/events.jsonl", None),
            ("toml", None),
            (".json", None),
            ("dir.json/notes", None),
        ] {
            assert_eq!(Structured::of(path), form, "{path}");
        }
    }
}

/// Every spelling of a credential through escapes that a guard must read through (#1295, NO-7,
/// #1304), shared by each guard's tests so every guard is asked the same list.
#[cfg(test)]
pub(crate) mod escaped {
    /// One spelling: the file it sits in, its text, the kind the project save and the settings
    /// editors name, and whether it is a bare credential that the token-only guards (the commit
    /// and push scan, the repo save) find too, rather than an assignment only the wider rule
    /// reads.
    pub(crate) struct Shape {
        pub path: &'static str,
        pub text: String,
        pub kind: &'static str,
        pub token: bool,
    }

    const AWS: &str = "AWS access key";
    const FORGE: &str = "a token by its forge's prefix";
    const ASSIGNED: &str = "credential assignment";

    /// The forge token every shape that needs one carries, unescaped.
    pub(crate) fn token() -> String {
        ["ghp", "_0123456789abcdefABCDEFghij"].concat()
    }

    pub(crate) fn shapes() -> Vec<Shape> {
        let token = token();
        let tail = &token[1..];
        let one = |path, text: String, kind, token| Shape {
            path,
            text,
            kind,
            token,
        };
        let manifest = "workspaces/alpha/workspace.json";
        vec![
            // #1295 and NO-7: a character written as an escape, JSON.
            one(
                manifest,
                r#"{"name": "alpha", "description": "\u0041KIAIOSFODNN7EXAMPLE"}"#.into(),
                AWS,
                true,
            ),
            one(
                manifest,
                r#"{"name": "alpha", "description": "AKIAIOSF\u004fDNN7EXAMPLE"}"#.into(),
                AWS,
                true,
            ),
            one(
                manifest,
                format!(r#"{{"name": "alpha", "description": "\u0067{tail}"}}"#),
                FORGE,
                true,
            ),
            one(
                manifest,
                r#"{"name": "alpha", "\u0041KIAIOSFODNN7EXAMPLE": true}"#.into(),
                AWS,
                true,
            ),
            // ... and TOML, `\U` and a quoted key included.
            one(
                "charter.toml",
                "[workspace]\ndefault = \"\\u0041KIAIOSFODNN7EXAMPLE\"\n".into(),
                AWS,
                true,
            ),
            one(
                "charter.toml",
                "[workspace]\ndefault = \"AKIA\\U00000049OSFODNN7EXAMPLE\"\n".into(),
                AWS,
                true,
            ),
            one(
                "charter.toml",
                "[extensions.stats.settings]\n\"pass\\u0077ord\" = \"hunter2hunter2\"\n".into(),
                ASSIGNED,
                false,
            ),
            // D-1295-6: an escaped control character in front of a credential.
            one(
                manifest,
                format!(r#"{{"name": "alpha", "description": "the deploy\t{token}"}}"#),
                FORGE,
                true,
            ),
            one(
                manifest,
                format!(r#"{{"name": "alpha", "description": "the deploy\n{token}"}}"#),
                FORGE,
                true,
            ),
            one(
                manifest,
                r#"{"name": "alpha", "description": "the deploy\npassword: hunter2hunter2"}"#
                    .into(),
                ASSIGNED,
                false,
            ),
            one(
                "charter.toml",
                format!("[workspace]\nnotes = [\"one\", \"the deploy\\t{token}\"]\n"),
                FORGE,
                true,
            ),
            // #1304: what the parse drops — a JSON key given twice keeps only its last value.
            one(
                manifest,
                format!(r#"{{"name": "alpha", "note": "\u0067{tail}", "note": "x"}}"#),
                FORGE,
                true,
            ),
            // ... and what does not parse at all: a TOML key given twice, JSON with comments
            // and a trailing comma, JSON5, JSON lines, a TOML file with no extension.
            one(
                "charter.toml",
                "[workspace]\ndefault = \"\\u0041KIAIOSFODNN7EXAMPLE\"\ndefault = 1\n".into(),
                AWS,
                true,
            ),
            one(
                ".vscode/settings.json",
                format!("// the deploy\n{{\n  \"note\": \"\\u0067{tail}\",\n}}\n"),
                FORGE,
                true,
            ),
            one(
                "config/app.json5",
                format!("{{note: '\\u0067{tail}'}}\n"),
                FORGE,
                true,
            ),
            one(
                "workspaces/alpha/events.jsonl",
                "{\"a\": 1}\n{\"note\": \"\\u0041KIAIOSFODNN7EXAMPLE\"}\n".into(),
                AWS,
                true,
            ),
            one(
                "deploy/settings",
                "[deploy]\nkey = \"AKIA\\U00000049OSFODNN7EXAMPLE\"\n".into(),
                AWS,
                true,
            ),
            // The other escapes a string can spell a character with: TOML 1.1's `\x`, and the
            // `\u{…}` of JavaScript and Rust.
            one(
                "deploy.toml",
                format!("[deploy]\nnote = \"\\x67{tail}\"\n"),
                FORGE,
                true,
            ),
            one(
                "scripts/deploy.js",
                format!("const note = \"\\u{{67}}{tail}\";\n"),
                FORGE,
                true,
            ), // D-1304-9: an escape the decoder cannot spell — YAML's `\v`, `\a`, `\0`, `\N`,
            // `\L`, `\_`, an octal escape — still ends the word in front of a credential.
            one(
                "deploy.yaml",
                format!("note: \"the deploy\\v{token}\"\n"),
                FORGE,
                true,
            ),
            one(
                "deploy.yaml",
                format!("note: \"the deploy\\a{token}\"\n"),
                FORGE,
                true,
            ),
            one(
                "deploy.yaml",
                format!("note: \"the deploy\\N{token}\"\n"),
                FORGE,
                true,
            ),
            one(
                "deploy.yaml",
                format!("note: \"the deploy\\L{token}\\_x\"\n"),
                FORGE,
                true,
            ),
            one(
                "deploy.c",
                format!("char *note = \"the deploy\\0{token}\";\n"),
                FORGE,
                true,
            ),
            one(
                "deploy.c",
                format!("char *note = \"the deploy\\012{token}\";\n"),
                FORGE,
                true,
            ),
            one(
                "deploy.c",
                format!("char *note = \"\\147{tail}\";\n"),
                FORGE,
                true,
            ),
            // D-1304-10: JSON inside a JSON string, its escapes escaped once more.
            one(
                "workspaces/alpha/events.jsonl",
                format!("{{\"tool\": \"{{\\\"a\\\": \\\"x\\\\n{token}\\\"}}\"}}\n"),
                FORGE,
                true,
            ),
            one(
                "workspaces/alpha/events.jsonl",
                format!("{{\"tool\": \"\\\\u0067{tail}\"}}\n"),
                FORGE,
                true,
            ),
            // #1315: TOML's line-ending backslash in a `"""` string joins its line to the
            // next, so a credential split across it reads whole — in a file with no extension,
            // and in a TOML file that does not parse.
            one(
                "deploy/settings",
                format!(
                    "[deploy]\nnote = \"\"\"{}\\\n    {}\"\"\"\n",
                    &token[..8],
                    &token[8..]
                ),
                FORGE,
                true,
            ),
            one(
                "deploy.toml",
                format!(
                    "[deploy]\nnote = \"\"\"{}\\  \n\n    {}\"\"\"\nnote = 1\n",
                    &token[..8],
                    &token[8..]
                ),
                FORGE,
                true,
            ),
        ]
    }

    /// Files with escapes and no credential, which every guard lets through: a decoded
    /// character, an escaped backslash in front of what would otherwise read as an escape, a
    /// Windows path, and an escaped newline in prose.
    pub(crate) fn clean() -> Vec<(&'static str, String)> {
        vec![
            (
                "workspaces/alpha/workspace.json",
                r#"{"name": "\u0061lpha", "description": "caf\u00e9 \u2014 the deploy\nruns nightly", "path": "C:\\Users\\ada\\new", "how": "a key starts \\u0041KIA"}"#
                    .into(),
            ),
            (
                "charter.toml",
                "[workspace]\ndefault = \"caf\\u00e9\"\nnote = \"one\\ttwo\\nthree\"\n".into(),
            ),
            (
                "src/main.rs",
                "fn main() {\n    println!(\"caf\\u{e9}\\n\\t\\\\done\");\n}\n".into(),
            ),
            // D-1315-6: a Markdown hard line break is no assignment across the break.
            (
                "workspaces/alpha/memory/rotation.md",
                "Rotate the token:\\\nrotated-weekly\n\npassword:\\\n  hunter22x\n".into(),
            ),
        ]
    }
}

#[cfg(test)]
mod escaped_tests {
    use super::*;

    #[test]
    fn every_escaped_spelling_is_a_secret_as_the_text_reads() {
        for shape in escaped::shapes() {
            assert_eq!(
                found(&shape.text),
                None,
                "{}: the raw scan already saw it",
                shape.text
            );
            let form = Structured::of(shape.path);
            assert_eq!(
                kind_as_read(form, &shape.text),
                Some(shape.kind),
                "{}",
                shape.text
            );
            assert_eq!(
                decoded_kind(form, &shape.text),
                Some(shape.kind),
                "{}",
                shape.text
            );
            if shape.token {
                assert_eq!(
                    token_kind_as_read(&shape.text),
                    Some(shape.kind),
                    "{}",
                    shape.text
                );
            }
        }
    }

    #[test]
    fn every_escaped_spelling_is_a_secret_with_no_form_to_parse_it_by() {
        // A field, a title, a log line: text no parse is asked of still reads through its
        // escapes, so a guard that has no file name answers as the save does (#1315). Every
        // bare credential; a quoted key is an assignment only to the parse.
        for shape in escaped::shapes().into_iter().filter(|shape| shape.token) {
            assert!(kind_as_read(None, &shape.text).is_some(), "{}", shape.text);
            let line = found_as_read(None, &shape.text);
            assert!(
                line.is_some_and(|(line, _)| line.is_none()),
                "{}",
                shape.text
            );
        }
        let token = escaped::token();
        assert_eq!(
            found_as_read(None, &format!("one\ntoken {token}\n")),
            Some((Some(2), "a token by its forge's prefix"))
        );
    }

    #[test]
    fn a_file_with_escapes_and_no_secret_is_clean_as_it_reads() {
        for (path, text) in escaped::clean() {
            let form = Structured::of(path);
            assert_eq!(kind_as_read(form, &text), None, "{text}");
            assert_eq!(token_kind_as_read(&text), None, "{text}");
            for line in text.lines() {
                assert_eq!(escaped_leaks(line), Vec::new(), "{line}");
            }
        }
    }

    #[test]
    fn each_escape_decodes_to_the_character_it_spells() {
        for (text, read) in [
            (r"\u0041", "A"),
            (r"\U00000041", "A"),
            (r"\x41", "A"),
            (r"\u{41}", "A"),
            (r"\ud83d\ude00", "\u{1F600}"),
            (r"\ud83d!", "\u{FFFD}!"),
            (r#"\n\t\r\b\f\e\"\/\\"#, "\n\t\r\u{8}\u{c}\u{1b}\"/\\"),
            (r"\\u0041", r"\u0041"),
            (r"\101\0", "A\0"),
            // What spells no character ends a word, and stays one character wide.
            (r"a\qb \u00zz \U0011FFFF", "a b  00zz  0011FFFF"),
            (r"\N{LINE FEED}", " {LINE FEED}"),
            (r"\% \~", r"\% \~"),
            // TOML's line-ending backslash: it, the line break and the blanks after it read as
            // nothing; one with more on its line, or an escaped one, is not one.
            ("one\\\n    two", "onetwo"),
            ("one\\ \t\r\n\n\t  two", "onetwo"),
            ("one\\ two", "one\\ two"),
            ("one\\\\\ntwo", "one\\\ntwo"),
        ] {
            assert_eq!(unescaped(text).as_deref().unwrap_or(text), read, "{text}");
        }
        assert_eq!(unescaped("no escape here"), None);
    }

    #[test]
    fn a_long_run_of_open_escapes_reads_in_linear_time() {
        // `\u{` with no `}` near it: each one looks a few bytes ahead, never to the end.
        // And backslashes that look for the end of their line: each looks past its own blanks.
        crate::lineartime::reads_in_linear_time(1 << 15, |escapes| {
            for text in [
                "\\u{".repeat(escapes),
                "\\  ".repeat(escapes),
                "\\ \n".repeat(escapes),
            ] {
                assert!(unescaped(&text).is_some() || !text.contains('\n'));
                assert_eq!(kind_as_read(None, &text), None);
                assert_eq!(token_kind_as_read(&text), None);
                assert_eq!(escaped_leaks(&text), Vec::new());
            }
        });
    }

    #[test]
    fn a_line_join_only_ever_adds_what_is_found() {
        // Joining `abc\` to the next line makes one word of `abc` and a token; the reading
        // without the join still finds the token (#1315).
        let token = escaped::token();
        let tail = &token[1..];
        for text in [
            format!("note = \"\"\"abc\\\n{token}\"\"\"\n"),
            format!("note = \"\"\"abc\\\n\\u0067{tail}\"\"\"\n"),
        ] {
            for form in [None, Some(Structured::Toml)] {
                assert!(kind_as_read(form, &text).is_some(), "{form:?}: {text}");
            }
            assert!(token_kind_as_read(&text).is_some(), "{text}");
        }
        let escaped_only = format!("abc\\\n\\u0067{tail}");
        assert_eq!(found(&escaped_only), None);
        assert!(decoded_kind(None, &escaped_only).is_some());
        let line = format!("abc\\ \\u0067{tail}");
        assert_eq!(escaped_leaks(&line).len(), 1, "{line}");
    }

    /// #1346: an assignment, or a JWT, whose value starts after a line-ending backslash in a
    /// `"""` string reads whole in a file of any name, parsed or not. Every value is built here,
    /// so no credential-shaped literal sits in the source.
    #[test]
    fn an_assignment_or_a_jwt_split_by_a_line_ending_backslash_is_read_in_any_file() {
        let word = ["hunt", "er2", "2x"].concat();
        let keyword = ["pass", "word"].concat();
        let head = ["ey", "JhbGciOiJIUzI1NiJ9"].concat();
        let claims = ["ey", "JzdWIiOiJaWlFRIn0"].concat();
        for (text, kind) in [
            (
                format!("[deploy]\n{keyword} = \"\"\"\\\n    {word}\"\"\"\n"),
                "credential assignment",
            ),
            (
                format!("[deploy]\n{keyword} = \"\"\"\\  \n\n  \t{word}\"\"\"\nnote = 1,\n"),
                "credential assignment",
            ),
            (format!("note = \"\"\"{head}.\\\n  {claims}\"\"\"\n"), "JWT"),
            (format!("note = \"\"\"{head}\\\n.{claims}\"\"\"\n"), "JWT"),
        ] {
            assert_eq!(found(&text), None, "the raw scan already saw it: {text}");
            for form in [None, Some(Structured::Json)] {
                assert_eq!(kind_as_read(form, &text), Some(kind), "{form:?}: {text}");
                assert_eq!(
                    found_as_read(form, &text),
                    Some((None, kind)),
                    "{form:?}: {text}"
                );
            }
        }
        // D-1315-6 holds: a Markdown hard break, and a value with no `"""` opener in front of
        // the break, are no assignment across it.
        for text in [
            format!("{keyword}:\\\n  {word}\n"),
            format!("{keyword} = \\\n  {word}\n"),
            format!("{keyword} = '''\\\n  {word}'''\n"),
            format!("Rotate the {keyword} = \"\"\" weekly\\\n{word}\n"),
        ] {
            assert_eq!(kind_as_read(None, &text), None, "{text}");
        }
    }

    #[test]
    fn a_line_of_many_distinct_values_reads_in_linear_time() {
        // Every value its own, so no seen list is short-cut by a repeat: each address is read
        // as written (`nb0x@…`) and as it reads (`b0x@…`).
        crate::lineartime::reads_in_linear_time(1 << 12, |values| {
            let line: String = (0..values)
                .map(|i| format!("\\nb{i}x@lovelace{i}.dev "))
                .collect();
            assert_eq!(escaped_leaks(&line).len(), values);
        });
    }

    #[test]
    fn json_inside_a_json_string_is_read_two_levels_down_and_no_further() {
        let token = escaped::token();
        let tail = &token[1..];
        assert_eq!(
            token_kind_as_read(&format!(r"\\u0067{tail}")),
            Some("a token by its forge's prefix")
        );
        assert_eq!(token_kind_as_read(&format!(r"\\\\u0067{tail}")), None);
    }

    #[test]
    fn an_escaped_leak_on_a_line_is_where_its_escapes_are_and_names_the_value_it_spells() {
        let token = escaped::token();
        let line = format!(r#"  "note": "\u0067{}","#, &token[1..]);
        let found = escaped_leaks(&line);
        assert_eq!(found.len(), 1, "{found:?}");
        let (leak, value) = &found[0];
        assert_eq!(leak.rule, "forge-token");
        assert_eq!(&line[leak.span.clone()], format!(r"\u0067{}", &token[1..]));
        assert_eq!(value, &token);
        // What the raw line already shows is not found a second time.
        let plain = format!(r#""note": "{token}", "x": "caf\u00e9""#);
        assert_eq!(leaks(&plain).len(), 1);
        assert_eq!(escaped_leaks(&plain), Vec::new());
        // A value its escapes make longer is its own, though the shorter one overlaps it.
        let longer = format!(r#""note": "{token}\u0041BC""#);
        let found = escaped_leaks(&longer);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].1, format!("{token}ABC"));
    }
}

/// The commit scan's wider rules (#773): the national ID numbers and the IBAN, each found only
/// when its check digit holds, and every gitleaks default rule anchored on a fixed vendor marker.
///
/// No credential- or ID-shaped literal sits in this source: every value is built from pieces
/// here, so the commit that adds it is not refused by the rules it adds.
#[cfg(test)]
mod wider_rule_tests {
    use super::{Certainty, Leak, Reach, every_leak_of, leak_rules, leaks, masked, sightings};

    /// Each line's rule ids, in the order they sit on the line.
    fn rules(line: &str) -> Vec<&'static str> {
        leaks(line).into_iter().map(|leak| leak.rule).collect()
    }

    /// `n` characters drawn in turn from `alphabet`: a made-up body of a token's own alphabet.
    fn body(alphabet: &str, n: usize) -> String {
        alphabet.chars().cycle().take(n).collect()
    }

    const ALNUM: &str = "aB3dE5gH7kM9pQ2rS4";
    const HEX: &str = "a1b2c3d4e5f67890";
    const UPPER: &str = "Q7R2S9T4V6W8X3Y5";
    const LOWER: &str = "q7r2s9t4v6w8x3y5";
    const LETTERS: &str = "qRsTuVwXyZ";

    /// `(rule id, a value of its kind, the same value with its check broken)`, each made of
    /// pieces. The broken one is the near-miss that must not be refused.
    fn personal() -> Vec<(&'static str, String, String)> {
        vec![
            // ISO 13616's own example, and with its check digits off by one.
            (
                "iban",
                ["DE89", " 3704 0044", " 0532 0130 00"].concat(),
                ["DE88", " 3704 0044", " 0532 0130 00"].concat(),
            ),
            (
                "iban",
                ["GB82", "WEST", "12345698765432"].concat(),
                ["GB83", "WEST", "12345698765432"].concat(),
            ),
            // HMRC's own documentation placeholder, QQ, is a prefix never issued.
            (
                "uk-nino",
                ["AB", " 12 34", " 56 C"].concat(),
                ["QQ", " 12 34", " 56 C"].concat(),
            ),
            (
                "ca-sin",
                ["046", " 454 ", "286"].concat(),
                ["046", " 454 ", "287"].concat(),
            ),
            (
                "in-aadhaar",
                ["2341", " 2341 ", "2346"].concat(),
                ["2341", " 2341 ", "2347"].concat(),
            ),
            (
                "de-steuer-id",
                ["86", " 095 742 ", "719"].concat(),
                ["86", " 095 742 ", "718"].concat(),
            ),
            (
                "es-dni",
                ["1234", "5678Z"].concat(),
                ["1234", "5678A"].concat(),
            ),
            (
                "es-dni",
                ["X123", "4567L"].concat(),
                ["X123", "4567M"].concat(),
            ),
            (
                "it-codice-fiscale",
                ["RSSMRA", "85T10A562S"].concat(),
                ["RSSMRA", "85T10A562T"].concat(),
            ),
            (
                "br-cpf",
                ["529.982", ".247-25"].concat(),
                ["529.982", ".247-24"].concat(),
            ),
            (
                "nl-bsn",
                ["BSN: ", "1112", "22333"].concat(),
                ["BSN: ", "1112", "22334"].concat(),
            ),
        ]
    }

    #[test]
    fn a_planted_iban_and_one_valid_id_of_each_kind_are_found_and_a_broken_check_is_not() {
        for (rule, value, broken) in personal() {
            let line = format!("customer = \"{value}\"");
            assert_eq!(rules(&line), vec![rule], "{}", masked(&value));
            let line = format!("customer = \"{broken}\"");
            assert_eq!(rules(&line), Vec::<&str>::new(), "{}", masked(&broken));
        }
    }

    #[test]
    fn an_id_is_found_as_the_number_and_not_the_word_in_front_of_it() {
        let line = ["Burgerservicenummer: ", "1112", "22333"].concat();
        let found = leaks(&line);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(&line[found[0].span.clone()], ["1112", "22333"].concat());
        // Its other spellings: the dotted one bare, an unspaced one after its name.
        for line in [
            ["1112", ".22.333"].concat(),
            ["CPF ", "5299822", "4725"].concat(),
            ["Aadhaar no. ", "234123", "412346"].concat(),
            ["SIN# ", "046454", "286"].concat(),
            ["Steuer-ID: ", "860957", "42719"].concat(),
            ["IdNr ", "860957", "42719"].concat(),
            ["AB", "123456C"].concat(),
        ] {
            assert_eq!(leaks(&line).len(), 1, "{}", masked(&line));
        }
    }

    #[test]
    fn a_codice_fiscale_whose_last_digits_were_replaced_by_letters_is_still_one() {
        // Omocodia: the last digit, 2, written as N, and the check letter worked out again.
        let line = ["RSSMRA", "85T10A56NH"].concat();
        assert_eq!(rules(&line), ["it-codice-fiscale"], "{}", masked(&line));
    }

    #[test]
    fn a_number_that_only_passes_a_check_is_not_an_id_without_its_spelling() {
        for line in [
            // Digits alone, which a timestamp or a row id can be, with no name in front.
            ["0464", "54286"].concat(),
            ["86095", "742719"].concat(),
            ["23412341", "2346"].concat(),
            ["5299822", "4725"].concat(),
            // A valid group inside a longer run of groups is a part of something else.
            ["046 454 ", "286 111"].concat(),
            ["9 2341 2341 ", "2346"].concat(),
            // `sin` the function, not the number.
            ["let y = sin(", "046454286", ");"].concat(),
            // An IBAN's shape under a country that has none, and one a digit short for its
            // country, each passing mod-97.
            ["ZZ22", "370400440532013000"].concat(),
            ["DE51", "37040044053201300"].concat(),
            // Steuer-IDs that pass their check digit with no digit repeated, or one digit
            // repeated ten times: neither is issued.
            ["12 345 ", "678 903"].concat(),
            ["11 111 ", "111 119"].concat(),
            // A CPF of one digit repeated passes its checks and is never issued.
            ["111.111", ".111-11"].concat(),
            // NINO's suffix is A to D, and BG/GB/NK/KN/TN/NT/ZZ are never issued.
            ["AB", "123456E"].concat(),
            ["GB", "123456A"].concat(),
            // Lower case is not how any of them is written.
            ["rssmra", "85t10a562s"].concat(),
            // Letters in every digit's place, or a letter before a digit there: never issued.
            // Each passes the check letter (runs of image data a sweep of history read as text).
            ["ZZXXWW", "VUTTVWVUTT"].concat(),
            ["RRRSSS", "RSSSRRRSSS"].concat(),
            ["PPQQPQ", "QQPQQQPPQQ"].concat(),
        ] {
            assert_eq!(rules(&line), Vec::<&str>::new(), "{}", masked(&line));
        }
    }

    /// `(gitleaks' rule id, its positive example, the rule here that finds it)`, for every
    /// gitleaks default rule whose match starts on, or is held by, a fixed vendor marker. The
    /// example is gitleaks' own where its test spells one, and otherwise the shape its test
    /// generates: the prefix and a body of the rule's own alphabet and length.
    fn anchored() -> Vec<(&'static str, String, &'static str)> {
        let b = body;
        vec![
            (
                "1password-secret-key",
                [
                    "A3-",
                    &b(UPPER, 6),
                    "-",
                    &b(UPPER, 11),
                    "-",
                    &b(UPPER, 5),
                    "-",
                    &b(UPPER, 5),
                    "-",
                    &b(UPPER, 5),
                ]
                .concat(),
                "1password-secret-key",
            ),
            (
                "1password-service-account-token",
                ["ops_", "eyJ", &b(ALNUM, 260)].concat(),
                "1password-service-account-token",
            ),
            (
                "adobe-client-secret",
                ["p8e-", &b(HEX, 32)].concat(),
                "adobe-client-secret",
            ),
            (
                "age-secret-key",
                ["AGE-SECRET-", "KEY-1", &"Q".repeat(58)].concat(),
                "age-secret-key",
            ),
            (
                "airtable-personnal-access-token",
                ["pat", &b(ALNUM, 14), ".", &b(HEX, 64)].concat(),
                "airtable-personal-access-token",
            ),
            (
                "alibaba-access-key-id",
                ["LTAI", &b(HEX, 20)].concat(),
                "alibaba-access-key-id",
            ),
            (
                "anthropic-api-key",
                ["sk-", "ant-api03-", &b(ALNUM, 93), "AA"].concat(),
                "forge-token",
            ),
            (
                "anthropic-admin-api-key",
                ["sk-", "ant-admin01-", &b(ALNUM, 93), "AA"].concat(),
                "forge-token",
            ),
            (
                "artifactory-api-key",
                ["AKCp", &b(ALNUM, 69)].concat(),
                "artifactory-api-key",
            ),
            (
                "artifactory-reference-token",
                ["cmVmd", &b(ALNUM, 59)].concat(),
                "artifactory-reference-token",
            ),
            (
                "authress-service-client-access-key",
                [
                    "sc_",
                    &b(LOWER, 12),
                    ".",
                    &b(LOWER, 5),
                    ".acc_",
                    &b(LOWER, 16),
                    ".",
                    &b(ALNUM, 40),
                ]
                .concat(),
                "authress-service-client-access-key",
            ),
            (
                "aws-access-token",
                ["AKIALALE", "MEL33243OLIB"].concat(),
                "aws-access-key",
            ),
            (
                "aws-access-token",
                ["ABIA", &b("QRSTVWXYZ234567", 16)].concat(),
                "aws-access-token",
            ),
            (
                "aws-access-token",
                ["ACCA", &b("QRSTVWXYZ234567", 16)].concat(),
                "aws-access-token",
            ),
            (
                "aws-access-token",
                ["A3T", "X", &b("QRSTVWXYZ234567", 16)].concat(),
                "aws-access-token",
            ),
            (
                "aws-amazon-bedrock-api-key-long-lived",
                ["ABSK", "QmVkcm9ja0FQSUtleS1", &b(ALNUM, 108), "="].concat(),
                "aws-amazon-bedrock-api-key",
            ),
            (
                "aws-amazon-bedrock-api-key-short-lived",
                ["bedrock-api-key-", "YmVkcm9jay5hbWF6b25hd3MuY29t"].concat(),
                "aws-amazon-bedrock-api-key",
            ),
            (
                "azure-ad-client-secret",
                [
                    "client_secret=",
                    "bP88Q~",
                    "rcBcYjzzOhg1Hnn76Wm3jGgakZiZ.8vMgR",
                ]
                .concat(),
                "azure-ad-client-secret",
            ),
            (
                "clickhouse-cloud-api-secret-key",
                ["4b1d", "bRdW3rOcB7xLthrM4BTBGK1qPLkHigpN1bXD6z"].concat(),
                "clickhouse-cloud-api-secret-key",
            ),
            (
                "clojars-api-token",
                ["CLOJARS_", &b(LOWER, 60)].concat(),
                "clojars-api-token",
            ),
            (
                "cloudflare-origin-ca-key",
                ["v1.0-", &b(HEX, 24), "-", &b(HEX, 146)].concat(),
                "cloudflare-origin-ca-key",
            ),
            (
                "databricks-api-token",
                ["dapi", &b(HEX, 32)].concat(),
                "databricks-token",
            ),
            (
                "digitalocean-access-token",
                ["doo_v1_", &b(HEX, 64)].concat(),
                "digitalocean-token",
            ),
            (
                "digitalocean-pat",
                ["dop_v1_", &b(HEX, 64)].concat(),
                "digitalocean-token",
            ),
            (
                "digitalocean-refresh-token",
                ["dor_v1_", &b(HEX, 64)].concat(),
                "digitalocean-token",
            ),
            (
                "doppler-api-token",
                ["dp.pt.", &b(ALNUM, 43)].concat(),
                "doppler-token",
            ),
            (
                "duffel-api-token",
                ["duffel_", "test_", &b(ALNUM, 43)].concat(),
                "duffel-api-token",
            ),
            (
                "dynatrace-api-token",
                ["dt0c01.", &b(UPPER, 24), ".", &b(ALNUM, 64)].concat(),
                "dynatrace-api-token",
            ),
            (
                "easypost-api-token",
                ["EZAK", &b(ALNUM, 54)].concat(),
                "easypost-api-token",
            ),
            (
                "easypost-test-api-token",
                ["EZTK", &b(ALNUM, 54)].concat(),
                "easypost-api-token",
            ),
            (
                "facebook-page-access-token",
                ["EAAM", &b(ALNUM, 110)].concat(),
                "facebook-page-access-token",
            ),
            (
                "flutterwave-public-key",
                ["FLWPUBK_", "TEST-", &b(HEX, 32), "-X"].concat(),
                "flutterwave-key",
            ),
            (
                "flutterwave-secret-key",
                ["FLWSECK_", "TEST-", &b(HEX, 32), "-X"].concat(),
                "flutterwave-key",
            ),
            (
                "flutterwave-encryption-key",
                ["FLWSECK_", "TEST-", &b(HEX, 12)].concat(),
                "flutterwave-key",
            ),
            (
                "flyio-access-token",
                ["fo1_", &b(ALNUM, 43)].concat(),
                "flyio-access-token",
            ),
            (
                "flyio-access-token",
                ["fm2_", &b(ALNUM, 120)].concat(),
                "flyio-access-token",
            ),
            (
                "frameio-api-token",
                ["fio-u-", &b(ALNUM, 64)].concat(),
                "frameio-api-token",
            ),
            (
                "gcp-api-key",
                ["AIza", &b(ALNUM, 35)].concat(),
                "forge-token",
            ),
            (
                "github-app-token",
                ["ghs", "_", &b(ALNUM, 36)].concat(),
                "forge-token",
            ),
            (
                "github-fine-grained-pat",
                ["github", "_pat_", &b(ALNUM, 82)].concat(),
                "forge-token",
            ),
            (
                "github-oauth",
                ["gho", "_", &b(ALNUM, 36)].concat(),
                "forge-token",
            ),
            (
                "github-pat",
                ["ghp", "_", &b(ALNUM, 36)].concat(),
                "forge-token",
            ),
            (
                "github-refresh-token",
                ["ghr", "_", &b(ALNUM, 36)].concat(),
                "forge-token",
            ),
            (
                "gitlab-cicd-job-token",
                ["glcbt-", "ab12_", &b(ALNUM, 20)].concat(),
                "forge-token",
            ),
            (
                "gitlab-deploy-token",
                ["gldt-", &b(ALNUM, 20)].concat(),
                "forge-token",
            ),
            (
                "gitlab-feature-flag-client-token",
                ["glffct-", &b(ALNUM, 20)].concat(),
                "forge-token",
            ),
            (
                "gitlab-feed-token",
                ["glft-", &b(ALNUM, 20)].concat(),
                "forge-token",
            ),
            (
                "gitlab-incoming-mail-token",
                ["glimt-", &b(ALNUM, 25)].concat(),
                "forge-token",
            ),
            (
                "gitlab-kubernetes-agent-token",
                ["glagent-", &b(ALNUM, 50)].concat(),
                "forge-token",
            ),
            (
                "gitlab-oauth-app-secret",
                ["gloas-", &b(ALNUM, 64)].concat(),
                "forge-token",
            ),
            (
                "gitlab-pat",
                ["glpat-", &b(ALNUM, 20)].concat(),
                "forge-token",
            ),
            (
                "gitlab-pat-routable",
                ["glpat-", &b(ALNUM, 30), ".01", &b(LOWER, 7)].concat(),
                "forge-token",
            ),
            (
                "gitlab-ptt",
                ["glptt-", &b(HEX, 40)].concat(),
                "forge-token",
            ),
            (
                "gitlab-rrt",
                ["GR1348", "941", &b(ALNUM, 20)].concat(),
                "gitlab-rrt",
            ),
            (
                "gitlab-runner-authentication-token",
                ["glrt-", &b(ALNUM, 20)].concat(),
                "forge-token",
            ),
            (
                "gitlab-runner-authentication-token-routable",
                ["glrt-", "t1_", &b(ALNUM, 30), ".01", &b(LOWER, 7)].concat(),
                "forge-token",
            ),
            (
                "gitlab-scim-token",
                ["glsoat-", &b(ALNUM, 20)].concat(),
                "forge-token",
            ),
            (
                "gitlab-session-cookie",
                ["_gitlab_", "session=", &b(LOWER, 32)].concat(),
                "gitlab-session-cookie",
            ),
            (
                "grafana-api-key",
                ["eyJrIjoi", &b(ALNUM, 80)].concat(),
                "grafana-api-key",
            ),
            (
                "grafana-cloud-api-token",
                ["glc_", &b(ALNUM, 40)].concat(),
                "grafana-token",
            ),
            (
                "grafana-service-account-token",
                ["glsa_", &b(ALNUM, 32), "_", &b(HEX, 8)].concat(),
                "grafana-token",
            ),
            (
                "harness-api-key",
                [
                    "pat.",
                    &b(ALNUM, 22),
                    ".",
                    &b(ALNUM, 24),
                    ".",
                    &b(ALNUM, 20),
                ]
                .concat(),
                "harness-api-key",
            ),
            (
                "hashicorp-tf-api-token",
                [&b(HEX, 14), ".atlas", "v1.", &b(ALNUM, 64)].concat(),
                "hashicorp-tf-api-token",
            ),
            (
                "heroku-api-key-v2",
                ["HRKU-", "AA", &b(ALNUM, 58)].concat(),
                "heroku-api-key-v2",
            ),
            (
                "huggingface-access-token",
                ["hf_", &b(LETTERS, 34)].concat(),
                "forge-token",
            ),
            (
                "huggingface-organization-api-token",
                ["api_org_", &b(LETTERS, 34)].concat(),
                "huggingface-organization-api-token",
            ),
            (
                "infracost-api-token",
                ["ico-", &b(ALNUM, 32)].concat(),
                "infracost-api-token",
            ),
            (
                "intra42-client-secret",
                ["s-s4t2ud-", &b(HEX, 64)].concat(),
                "intra42-client-secret",
            ),
            (
                "linear-api-key",
                ["lin_api_", &b(ALNUM, 40)].concat(),
                "linear-key",
            ),
            (
                "maxmind-license-key",
                ["w5fruZ_8ZUsgYLu8vwgb3", "yKsgMna3uIF9Oa4_mmk"].concat(),
                "maxmind-license-key",
            ),
            (
                "microsoft-teams-webhook",
                [
                    "https://mycompany.webhook.office.com/webhookb2/",
                    &b(LOWER, 8),
                    "-",
                    &b(LOWER, 4),
                    "-",
                    &b(LOWER, 4),
                    "-",
                    &b(LOWER, 4),
                    "-",
                    &b(LOWER, 12),
                    "@",
                    &b(LOWER, 8),
                    "-",
                    &b(LOWER, 4),
                    "-",
                    &b(LOWER, 4),
                    "-",
                    &b(LOWER, 4),
                    "-",
                    &b(LOWER, 12),
                    "/IncomingWebhook/",
                    &b(LOWER, 32),
                    "/",
                    &b(LOWER, 8),
                    "-",
                    &b(LOWER, 4),
                    "-",
                    &b(LOWER, 4),
                    "-",
                    &b(LOWER, 4),
                    "-",
                    &b(LOWER, 12),
                ]
                .concat(),
                "microsoft-teams-webhook",
            ),
            (
                "notion-api-token",
                ["ntn_", "456476151729", "vWBETTAc421EJdkefwPvw8dfNt2oszUa7v"].concat(),
                "notion-api-token",
            ),
            (
                "npm-access-token",
                ["npm_", &b(ALNUM, 36)].concat(),
                "forge-token",
            ),
            (
                "octopus-deploy-api-key",
                ["API-", &b(UPPER, 26)].concat(),
                "octopus-deploy-api-key",
            ),
            (
                "openai-api-key",
                ["sk-", "proj-", &b(ALNUM, 74), "T3Blbk", "FJ", &b(ALNUM, 74)].concat(),
                "forge-token",
            ),
            (
                "openshift-user-token",
                ["sha256~", &b(ALNUM, 43)].concat(),
                "openshift-user-token",
            ),
            (
                "perplexity-api-key",
                ["pplx-", &b(ALNUM, 48)].concat(),
                "perplexity-api-key",
            ),
            (
                "planetscale-api-token",
                ["pscale_", "tkn_", &b(ALNUM, 40)].concat(),
                "planetscale-token",
            ),
            (
                "planetscale-oauth-token",
                ["pscale_", "oauth_", &b(ALNUM, 40)].concat(),
                "planetscale-token",
            ),
            (
                "planetscale-password",
                ["pscale_", "pw_", &b(ALNUM, 40)].concat(),
                "planetscale-token",
            ),
            (
                "postman-api-token",
                ["PMAK-", &b(HEX, 24), "-", &b(HEX, 34)].concat(),
                "postman-key",
            ),
            (
                "prefect-api-token",
                ["pnu_", &b(ALNUM, 36)].concat(),
                "prefect-api-token",
            ),
            (
                "private-key",
                ["-----BEGIN ", "PRIVATE KEY-----", &b(ALNUM, 64)].concat(),
                "private-key",
            ),
            (
                "pulumi-api-token",
                ["pul-", &b(HEX, 40)].concat(),
                "pulumi-api-token",
            ),
            (
                "pypi-upload-token",
                ["pypi-", "AgEIcHlwaS5vcmc", &b(ALNUM, 60)].concat(),
                "forge-token",
            ),
            (
                "readme-api-token",
                ["rdme_", &b(LOWER, 70)].concat(),
                "readme-api-token",
            ),
            (
                "rubygems-api-token",
                ["rubygems_", &b(HEX, 48)].concat(),
                "rubygems-api-token",
            ),
            (
                "scalingo-api-token",
                ["tk-us-", &b(ALNUM, 48)].concat(),
                "scalingo-api-token",
            ),
            (
                "sendgrid-api-token",
                ["SG.", &b(ALNUM, 66)].concat(),
                "sendgrid-key",
            ),
            (
                "sendinblue-api-token",
                ["xkeysib-", &b(HEX, 64), "-", &b(ALNUM, 16)].concat(),
                "sendinblue-api-token",
            ),
            (
                "sentry-org-token",
                [
                    "sntrys_",
                    "eyJpYXQiO",
                    &b(ALNUM, 20),
                    "LCJyZWdpb25fdXJs",
                    &b(ALNUM, 20),
                    "_",
                    &b(ALNUM, 43),
                ]
                .concat(),
                "sentry-token",
            ),
            (
                "sentry-user-token",
                ["sntryu_", &b(HEX, 64)].concat(),
                "sentry-token",
            ),
            (
                "settlemint-application-access-token",
                ["sm_aat_", &b(ALNUM, 16)].concat(),
                "settlemint-token",
            ),
            (
                "settlemint-personal-access-token",
                ["sm_pat_", &b(ALNUM, 16)].concat(),
                "settlemint-token",
            ),
            (
                "settlemint-service-access-token",
                ["sm_sat_", &b(ALNUM, 16)].concat(),
                "settlemint-token",
            ),
            (
                "shippo-api-token",
                ["shippo_", "live_", &b(HEX, 40)].concat(),
                "shippo-api-token",
            ),
            (
                "shopify-access-token",
                ["shpat_", &b(HEX, 32)].concat(),
                "shopify-token",
            ),
            (
                "shopify-custom-access-token",
                ["shpca_", &b(HEX, 32)].concat(),
                "shopify-token",
            ),
            (
                "shopify-private-app-access-token",
                ["shppa_", &b(HEX, 32)].concat(),
                "shopify-token",
            ),
            (
                "shopify-shared-secret",
                ["shpss_", &b(HEX, 32)].concat(),
                "shopify-token",
            ),
            (
                "sidekiq-sensitive-url",
                ["https://cafebabe:", "deadbeef@gems", ".contribsys.com/"].concat(),
                "sidekiq-sensitive-url",
            ),
            (
                "slack-app-token",
                ["xapp-", "1-A1-1-a1"].concat(),
                "slack-token",
            ),
            (
                "slack-bot-token",
                ["xoxb-", "1234567890-", "1234567890", &b(ALNUM, 24)].concat(),
                "forge-token",
            ),
            (
                "slack-config-access-token",
                ["xoxe.", "xoxp-", "1-", &b(UPPER, 163)].concat(),
                "forge-token",
            ),
            (
                "slack-config-refresh-token",
                ["xoxe-", "1-", &b(UPPER, 146)].concat(),
                "slack-token",
            ),
            (
                "slack-legacy-bot-token",
                ["xoxb-", "12345678-", &b(ALNUM, 20)].concat(),
                "forge-token",
            ),
            (
                "slack-legacy-token",
                ["xoxo-", "1-2-3-", &b(HEX, 12)].concat(),
                "slack-token",
            ),
            (
                "slack-legacy-workspace-token",
                ["xoxa-", &b(ALNUM, 8)].concat(),
                "slack-token",
            ),
            (
                "slack-user-token",
                ["xoxe-", "1234567890-1234567890-1234567890-", &b(ALNUM, 30)].concat(),
                "slack-token",
            ),
            (
                "slack-webhook-url",
                ["https://hooks.slack.com/", "services/", &b(ALNUM, 44)].concat(),
                "slack-webhook",
            ),
            (
                "sourcegraph-access-token",
                [
                    "sgp_",
                    "AaD80dc6E02eCAE1_",
                    "d3cba16CC0F18fA14A2EFB61CbDFceEBf9fAD16b",
                ]
                .concat(),
                "sourcegraph-access-token",
            ),
            (
                "square-access-token",
                ["sq0atp-", &b(ALNUM, 22)].concat(),
                "square-access-token",
            ),
            (
                "stripe-access-token",
                ["rk_", "test_", &b(ALNUM, 10)].concat(),
                "stripe-access-token",
            ),
            (
                "twilio-api-key",
                ["SK", &b(HEX, 32)].concat(),
                "twilio-api-key",
            ),
            (
                "vault-batch-token",
                ["hvb.", &b(ALNUM, 140)].concat(),
                "vault-token",
            ),
            (
                "vault-service-token",
                ["hvs.", &b(ALNUM, 100)].concat(),
                "vault-token",
            ),
        ]
    }

    /// A save holds back what its own push would refuse (ADR 0141): each credential rule's example
    /// is a definite finding of the scan a save asks.
    #[test]
    fn a_save_finds_every_credential_the_push_scan_does() {
        for (gitleaks, example, rule) in anchored() {
            let text = format!("# a note\n\nvalue = \"{example}\"\n");
            let found = sightings(None, &text);
            assert!(
                found.iter().any(|one| one.rule == rule
                    && one.line == Some(3)
                    && one.certainty == Certainty::Definite),
                "{gitleaks} was not found by {rule}: {:?}",
                found.iter().map(|one| one.rule).collect::<Vec<_>>()
            );
        }
        let address = ["ada", "@", "lovelace.dev"].concat();
        assert!(sightings(None, &format!("write to {address}\n")).is_empty());
    }

    #[test]
    fn every_anchored_gitleaks_rule_finds_gitleaks_own_example() {
        for (gitleaks, example, rule) in anchored() {
            let line = format!("value = \"{example}\"");
            let at = line.find(&example).expect("the example is on its line");
            let found = leaks(&line);
            assert!(
                found.iter().any(|leak| leak.rule == rule
                    && leak.span.start < at + example.len()
                    && leak.span.end > at),
                "gitleaks' {gitleaks} was not found by {rule}: {:?}",
                found.iter().map(|l| l.rule).collect::<Vec<_>>()
            );
        }
    }

    /// `(rule id, a near-miss: the vendor's marker with a body that is not its token)`, one per
    /// rule this file adds for gitleaks: a body too short, the wrong case, or the marker inside
    /// a longer word.
    fn near_misses() -> Vec<(&'static str, String)> {
        let b = body;
        vec![
            (
                "1password-secret-key",
                ["A3-", &b(UPPER, 6), "-", &b(UPPER, 11), "-", &b(UPPER, 5)].concat(),
            ),
            (
                "1password-service-account-token",
                ["ops_", "eyJ", &b(ALNUM, 100)].concat(),
            ),
            ("adobe-client-secret", ["p8e-", &b(HEX, 20)].concat()),
            (
                "age-secret-key",
                ["AGE-SECRET-", "KEY-1", &"Q".repeat(40)].concat(),
            ),
            (
                "airtable-personal-access-token",
                ["pat", &b(ALNUM, 14), ".", &b(HEX, 30)].concat(),
            ),
            ("alibaba-access-key-id", ["LTAI", &b(HEX, 10)].concat()),
            ("artifactory-api-key", ["AkCp", &b(ALNUM, 69)].concat()),
            (
                "artifactory-reference-token",
                ["cmVMd", &b(ALNUM, 59)].concat(),
            ),
            (
                "authress-service-client-access-key",
                [
                    "sc_",
                    &b(LOWER, 12),
                    ".",
                    &b(LOWER, 5),
                    ".ACC_",
                    &b(LOWER, 16),
                    ".",
                    &b(ALNUM, 40),
                ]
                .concat(),
            ),
            (
                "aws-access-token",
                ["ABIA", &b("qrstvwxyz234567", 16)].concat(),
            ),
            (
                "aws-amazon-bedrock-api-key",
                ["ABSK", &b(ALNUM, 60)].concat(),
            ),
            (
                "azure-ad-client-secret",
                ["client_secret=", "bP88Q~", &b(ALNUM, 12)].concat(),
            ),
            (
                "clickhouse-cloud-api-secret-key",
                ["adf4b1d", &b(ALNUM, 38)].concat(),
            ),
            ("clojars-api-token", ["CLOJARS_", &b(LOWER, 30)].concat()),
            (
                "cloudflare-origin-ca-key",
                ["v1.0-", &b(HEX, 24), "-", &b(HEX, 60)].concat(),
            ),
            (
                "duffel-api-token",
                ["duffel_", "prod_", &b(ALNUM, 43)].concat(),
            ),
            (
                "dynatrace-api-token",
                ["dt0c01.", &b(UPPER, 24), ".", &b(ALNUM, 30)].concat(),
            ),
            ("easypost-api-token", ["EZAK", &b(ALNUM, 30)].concat()),
            (
                "facebook-page-access-token",
                ["EAAM", &b(ALNUM, 50)].concat(),
            ),
            (
                "flutterwave-key",
                ["FLWSECK_", "LIVE-", &b(HEX, 32), "-X"].concat(),
            ),
            ("flyio-access-token", ["fo1_", &b(ALNUM, 20)].concat()),
            ("frameio-api-token", ["fio-u-", &b(ALNUM, 30)].concat()),
            ("gitlab-rrt", ["GR1348", "941", &b(ALNUM, 10)].concat()),
            (
                "gitlab-session-cookie",
                ["_gitlab_", "session=", &b(LOWER, 10)].concat(),
            ),
            ("grafana-api-key", ["eyJrIjoi", &b(ALNUM, 30)].concat()),
            (
                "harness-api-key",
                ["pat.", &b(ALNUM, 22), ".", &b(ALNUM, 24)].concat(),
            ),
            (
                "hashicorp-tf-api-token",
                [&b(HEX, 14), ".ATLAS", "V1.", &b(ALNUM, 64)].concat(),
            ),
            ("heroku-api-key-v2", ["HRKU-", "AA", &b(ALNUM, 20)].concat()),
            (
                "huggingface-organization-api-token",
                ["api_org_", &b(LETTERS, 10)].concat(),
            ),
            ("infracost-api-token", ["ico-", &b(ALNUM, 12)].concat()),
            ("intra42-client-secret", ["s-s4t2xx-", &b(HEX, 64)].concat()),
            (
                "maxmind-license-key",
                [&b(ALNUM, 6), "_", &b(ALNUM, 29), "_mmx"].concat(),
            ),
            (
                "microsoft-teams-webhook",
                "https://mycompany.webhook.office.com/webhookb2/".to_owned(),
            ),
            ("notion-api-token", ["ntn_", "12345678901", "abc"].concat()),
            ("octopus-deploy-api-key", ["API-", &b(UPPER, 32)].concat()),
            ("openshift-user-token", ["sha256~", &b(ALNUM, 20)].concat()),
            ("perplexity-api-key", ["pplx-", &b(ALNUM, 20)].concat()),
            (
                "planetscale-token",
                ["pscale_", "tkn_", &b(ALNUM, 10)].concat(),
            ),
            ("prefect-api-token", ["pnu_", &b(ALNUM, 20)].concat()),
            ("pulumi-api-token", ["pul-", &b(HEX, 20)].concat()),
            ("readme-api-token", ["rdme_", &b(LOWER, 30)].concat()),
            ("rubygems-api-token", ["rubygems_", &b(HEX, 20)].concat()),
            ("scalingo-api-token", ["tk-us-", &b(ALNUM, 20)].concat()),
            ("sendinblue-api-token", ["xkeysib-", &b(HEX, 30)].concat()),
            (
                "sentry-token",
                ["sntrys_", &b(ALNUM, 90), "_", &b(ALNUM, 43)].concat(),
            ),
            ("settlemint-token", ["sm_pat_", &b(ALNUM, 8)].concat()),
            (
                "shippo-api-token",
                ["shippo_", "prod_", &b(HEX, 40)].concat(),
            ),
            (
                "sidekiq-sensitive-url",
                "https://gems.contribsys.com/".to_owned(),
            ),
            ("slack-token", ["xoxo-", "abc"].concat()),
            ("sourcegraph-access-token", ["sgp_", &b(HEX, 20)].concat()),
            ("square-access-token", ["sq0atp-", &b(ALNUM, 10)].concat()),
            (
                "stripe-access-token",
                ["rk_", "test_", &b(ALNUM, 5)].concat(),
            ),
            ("twilio-api-key", ["SK", &b(HEX, 20)].concat()),
            ("vault-token", ["hvs.", &b(ALNUM, 40)].concat()),
        ]
    }

    #[test]
    fn a_near_miss_of_each_new_vendor_rule_is_not_refused() {
        let added: Vec<&str> = near_misses().iter().map(|(rule, _)| *rule).collect();
        for (rule, line) in near_misses() {
            let line = format!("value = \"{line}\"");
            assert_eq!(
                rules(&line),
                Vec::<&str>::new(),
                "{rule}: {}",
                masked(&line)
            );
        }
        // Each rule this file adds has its near-miss here, and each near-miss names a rule.
        let ids: Vec<&str> = leak_rules().iter().map(|(id, _)| *id).collect();
        for rule in &added {
            assert!(ids.contains(rule), "{rule} is not a rule");
        }
    }

    #[test]
    fn ordinary_code_is_still_not_a_leak_under_the_wider_rules() {
        for line in [
            "let api = format!(\"API-{}\", version);",
            "let sk = SK_DEFAULT; // twilio",
            "fn sin(x: f64) -> f64 { x.sin() }",
            "SELECT id FROM accounts WHERE iban IS NOT NULL;",
            "const BSN_LENGTH: usize = 9;",
            "let pattern = \"sha256~\";",
            "https://hooks.slack.com/services/",
            "version 1.0-beta",
            "let hash = \"4b1d\";",
            "let id = 12345678;",
            "pat.name = value.trim();",
        ] {
            assert_eq!(rules(line), Vec::<&str>::new(), "{line}");
        }
    }

    /// A line's hits, in order, each as its rule and span.
    fn hits(line: &str, prefiltered: bool) -> Vec<(&'static str, std::ops::Range<usize>)> {
        let mut hits: Vec<_> = every_leak_of(line, prefiltered, Reach::Refused)
            .into_iter()
            .map(|Leak { rule, span, .. }| (rule, span))
            .collect();
        hits.sort_by_key(|(rule, span)| (span.start, span.end, *rule));
        hits
    }

    /// #1800: the keyword and personal-data prefilters only skip rules that would find nothing.
    /// Every planted value, near-miss and personal datum, this file's and the diff scan's own
    /// lines, and each of those in upper case and with the two characters outside ASCII that a
    /// `(?i)` rule reads as an ASCII letter (`ſ` for s, the Kelvin sign for k), find the same
    /// with the prefilters as with every rule asked.
    #[test]
    fn the_prefilters_never_hide_a_hit() {
        let mut lines: Vec<String> = anchored()
            .into_iter()
            .map(|(_, example, _)| format!("value = \"{example}\""))
            .chain(near_misses().into_iter().map(|(_, line)| line))
            .chain(
                personal()
                    .into_iter()
                    .flat_map(|(_, value, broken)| [value, broken]),
            )
            .chain(
                [include_str!("secretshape.rs"), include_str!("diffscan.rs")]
                    .into_iter()
                    .flat_map(str::lines)
                    .map(str::to_owned),
            )
            .collect();
        let folded: Vec<String> = lines
            .iter()
            .flat_map(|line| {
                [
                    line.to_uppercase(),
                    line.replace('s', "ſ").replace('k', "\u{212A}"),
                    line.replace('S', "ſ").replace('K', "\u{212A}"),
                ]
            })
            .collect();
        lines.extend(folded);
        let mut found = 0;
        for line in &lines {
            let asked = hits(line, false);
            assert_eq!(hits(line, true), asked, "{line}");
            found += asked.len();
        }
        // The corpus is one that finds things, so agreeing is not agreeing on nothing.
        assert!(found > 200, "{found}");
    }

    /// #1800: a `(?i)` vendor rule reads `ſ` as `s`, so its keyword does too.
    #[test]
    fn a_folded_marker_still_reaches_its_case_insensitive_rule() {
        let token = ["CLOJAR", "\u{17F}", "_", &body(ALNUM, 60)].concat();
        assert_eq!(
            rules(&format!("token = \"{token}\"")),
            ["clojars-api-token"]
        );
    }

    #[test]
    fn a_refusal_shows_an_id_masked_and_never_whole() {
        for (_, value, _) in personal() {
            let shown = masked(&value);
            assert!(!shown.contains(&value), "{shown}");
            let digits: String = value.chars().filter(char::is_ascii_alphanumeric).collect();
            let kept: String = shown.chars().filter(char::is_ascii_alphanumeric).collect();
            assert!(kept.len() <= 4 && digits.len() > kept.len(), "{shown}");
        }
    }
}

#[cfg(test)]
mod whole_and_by_line_tests {
    //! [`leak_spans_whole_and_by_line`] is a cheaper way to ask what a masking caller asked
    //! before (#5672): [`leak_spans`] of the whole text, then of each line. A masked span that
    //! moved would let a credential into the project index, so it is held to the same answer,
    //! span for span and kind for kind, over every sample this module's tests write, over those
    //! samples joined into texts of many lines, and over texts made at random from the shapes the
    //! rules look for.

    use proptest::prelude::*;

    use super::{leak_spans, leak_spans_whole_and_by_line, mapped_readings, pii_rules, with_joins};

    /// What was asked before: [`leak_spans`] over the whole text, then over each line.
    fn asked_each_time(text: &str) -> Vec<(std::ops::Range<usize>, &'static str)> {
        let mut spans = leak_spans(text);
        let mut at = 0;
        for line in text.split_inclusive('\n') {
            spans.extend(
                leak_spans(line)
                    .into_iter()
                    .map(|(span, kind)| (span.start + at..span.end + at, kind)),
            );
            at += line.len();
        }
        spans
    }

    /// Every string literal in this file — each test's sample — with its escapes read.
    fn samples() -> Vec<String> {
        let source = include_str!("secretshape.rs");
        let quoted = regex::Regex::new(r#"r(#*)"|"((?:[^"\\]|\\.)*)""#).expect("a test pattern");
        let mut out = Vec::new();
        let mut from = 0;
        while let Some(caps) = quoted.captures_at(source, from) {
            let whole = caps.get(0).expect("group 0");
            if let Some(hashes) = caps.get(1) {
                let close = format!("\"{}", hashes.as_str());
                let Some(end) = source[whole.end()..].find(&close) else {
                    break;
                };
                out.push(source[whole.end()..whole.end() + end].to_owned());
                from = whole.end() + end + close.len();
            } else {
                if let Some(read) = rust_unescaped(&caps[2]) {
                    out.push(read);
                }
                from = whole.end();
            }
        }
        out
    }

    /// A Rust string literal's body read as Rust reads it; `None` for an escape this does not
    /// know, which only drops that sample.
    fn rust_unescaped(body: &str) -> Option<String> {
        let mut out = String::new();
        let mut chars = body.chars();
        while let Some(c) = chars.next() {
            if c != '\\' {
                out.push(c);
                continue;
            }
            match chars.next()? {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'r' => out.push('\r'),
                '0' => out.push('\0'),
                '\\' => out.push('\\'),
                '"' => out.push('"'),
                '\'' => out.push('\''),
                'x' => {
                    let hex: String = chars.by_ref().take(2).collect();
                    out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                }
                'u' => {
                    let braced: String = chars.by_ref().take_while(|c| *c != '}').collect();
                    let hex = braced.strip_prefix('{')?;
                    out.push(char::from_u32(u32::from_str_radix(hex, 16).ok()?)?);
                }
                '\n' => {
                    let rest: String = chars.collect();
                    out.push_str(&rust_unescaped(rest.trim_start())?);
                    return Some(out);
                }
                _ => return None,
            }
        }
        Some(out)
    }

    #[test]
    fn every_sample_this_module_tests_is_masked_as_asking_each_time_masked_it() {
        let samples = samples();
        assert!(samples.len() > 1_000, "{} samples read", samples.len());
        for text in &samples {
            assert_eq!(
                leak_spans_whole_and_by_line(text),
                asked_each_time(text),
                "{text:?}"
            );
        }
    }

    #[test]
    fn the_samples_joined_into_texts_of_many_lines_are_masked_as_before() {
        // Neighbours joined, so a sample's tail meets the next one's head across a line break, as
        // in a memory: an assignment whose value is on the next line, an escape that joins two.
        let samples = samples();
        for width in [2, 3, 5, 8] {
            for group in samples.chunks(width) {
                for joint in ["\n", "\\\n", "\r\n", " \n\n"] {
                    let text = group.join(joint);
                    assert_eq!(
                        leak_spans_whole_and_by_line(&text),
                        asked_each_time(&text),
                        "{text:?}"
                    );
                }
            }
        }
        let all = samples.join("\n");
        assert_eq!(leak_spans_whole_and_by_line(&all), asked_each_time(&all));
    }

    /// Pieces of what the rules look for, and of what stands around it. Every value is put
    /// together at run time, so none is written in this file.
    fn piece() -> impl Strategy<Value = String> {
        let token = ["ghp", "_", "Zq7Xw3Vb9Nc5Mk1Lp8Rt2Ys6Ud4Fh0Gj3Ka5"].concat();
        let aws = ["AKIA", "IOSFODNN7EXAMPLE"].concat();
        prop_oneof![
            Just("\n".to_owned()),
            Just("\r\n".to_owned()),
            Just("\\\n".to_owned()),
            Just("\\n".to_owned()),
            Just("\\u0041".to_owned()),
            Just("\\\\".to_owned()),
            Just(" ".to_owned()),
            Just("-".to_owned()),
            Just(".".to_owned()),
            Just("/".to_owned()),
            Just(": ".to_owned()),
            Just("é".to_owned()),
            Just("—".to_owned()),
            Just("⚠️".to_owned()),
            Just("İ".to_owned()),
            Just("token".to_owned()),
            Just("password = ".to_owned()),
            Just("hunter2is".to_owned()),
            Just(["ada", "@lovelace.dev"].concat()),
            Just(["4111 1111", " 1111 1111"].concat()),
            Just(["123-45", "-6789"].concat()),
            Just(["GB82", "WEST1234", "5698765432"].concat()),
            Just(["QQ 12", " 34 56 C"].concat()),
            Just(["SIN 046", " 454 286"].concat()),
            Just(["BSN: 111", "222333"].concat()),
            Just(["1234", "5678Z"].concat()),
            Just(["RSSMRA85", "T10A562S"].concat()),
            Just(["CPF 529.982", ".247-25"].concat()),
            Just(["aadhaar 2345", " 6789 0123"].concat()),
            Just(["steuer-id 12 345", " 678 903"].concat()),
            Just(token),
            Just(aws),
            "[0-9]{1,12}",
            "[A-Za-z0-9_]{1,20}",
        ]
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(2_000))]

        #[test]
        fn a_text_made_of_the_shapes_the_rules_read_is_masked_as_before(
            pieces in proptest::collection::vec(piece(), 1..40),
        ) {
            let text = pieces.concat();
            prop_assert_eq!(leak_spans_whole_and_by_line(&text), asked_each_time(&text));
        }
    }

    #[test]
    fn every_personal_rule_stops_at_a_line_break() {
        use regex_syntax::hir::{Class, Hir, HirKind, Look};

        /// Whether `hir` can match a line break, or asks of where a line starts or ends.
        fn reads_a_line_break(hir: &Hir) -> bool {
            match hir.kind() {
                HirKind::Empty => false,
                HirKind::Literal(literal) => literal.0.contains(&b'\n'),
                HirKind::Class(Class::Unicode(class)) => class
                    .ranges()
                    .iter()
                    .any(|r| r.start() <= '\n' && '\n' <= r.end()),
                HirKind::Class(Class::Bytes(class)) => class
                    .ranges()
                    .iter()
                    .any(|r| r.start() <= b'\n' && b'\n' <= r.end()),
                // Only a word boundary, which a line break and the end of a text answer alike.
                HirKind::Look(look) => !matches!(
                    look,
                    Look::WordUnicode
                        | Look::WordAscii
                        | Look::WordUnicodeNegate
                        | Look::WordAsciiNegate
                ),
                HirKind::Repetition(repetition) => reads_a_line_break(&repetition.sub),
                HirKind::Capture(capture) => reads_a_line_break(&capture.sub),
                HirKind::Concat(all) | HirKind::Alternation(all) => {
                    all.iter().any(reads_a_line_break)
                }
            }
        }

        for (id, _, pattern, _) in pii_rules() {
            let hir = regex_syntax::parse(&pattern).expect("a pattern this module wrote");
            assert!(!reads_a_line_break(&hir), "{id} can read past a line break");
        }
    }

    #[test]
    fn a_text_with_no_backslash_has_no_reading_but_itself() {
        // Why a line with no backslash is not asked for its escaped readings at all.
        for text in samples().iter().filter(|text| !text.contains('\\')) {
            assert!(
                mapped_readings(text, true, super::Joins::Kept).is_empty(),
                "{text:?}"
            );
            assert!(with_joins(text, true).is_empty(), "{text:?}");
        }
    }
}

/// #5954: a credential spelled through HTML character references or percent-encoding, as an
/// artifact's page may hold one, reads as the credential it spells.
#[cfg(test)]
mod web_encoded_tests {
    use super::*;

    /// A forge token, then each spelling a page may give it, none of which the scan as written
    /// sees. Built here, so no credential-shaped literal sits in the source.
    fn spellings() -> Vec<String> {
        let token = escaped::token();
        let tail = &token[1..];
        let head = &token[..4];
        let rest = &token[4..];
        vec![
            // A decimal and a hex character reference, with and without the semicolon.
            format!("<p>&#103;{tail}</p>"),
            format!("<p>&#x67;{tail}</p>"),
            format!("<p>&#X67{tail}</p>"),
            // A named reference for the underscore.
            format!("<p>{}&lowbar;{rest}</p>", &head[..3]),
            // Percent-encoding, as in a link.
            format!("<a href=\"https://example.com/?t=%67{tail}\">x</a>"),
            format!(
                "<a href=\"https://example.com/?t={}%5F{rest}\">x</a>",
                &head[..3]
            ),
            // An entity whose text is a percent escape, and a percent escape of an ampersand.
            format!("<p>&#37;67{tail}</p>"),
            format!("<p>%26#x67;{tail}</p>"),
            // A JS escape inside an attribute's entity-encoded text.
            format!("<p data-x=\"&#92;u0067{tail}\"></p>"),
        ]
    }

    #[test]
    fn a_token_behind_html_entities_or_percent_encoding_reads_as_the_token() {
        for text in spellings() {
            assert_eq!(found(&text), None, "the scan as written already saw {text}");
            for form in [None, Structured::of("workspaces/a/artifacts/b/index.html")] {
                assert!(decoded_kind(form, &text).is_some(), "{text}");
                assert!(kind_as_read(form, &text).is_some(), "{text}");
                assert_eq!(
                    found_as_read(form, &text).map(|(line, _)| line),
                    Some(None),
                    "{text}"
                );
            }
            assert!(token_kind_as_read(&text).is_some(), "{text}");
        }
    }

    #[test]
    fn each_reference_reads_as_the_character_it_spells_and_no_further() {
        for (text, read) in [
            ("a&#65;b", Some("aAb")),
            ("a&#x41;b&#X42", Some("aAbB")),
            ("&#0065;&#x00041;", Some("AA")),
            ("&amp;lt; &lt &LT; &quot;", Some("&lt; < < \"")),
            ("&lowbar;&UnderBar;&sol;&bsol;", Some("__/\\")),
            ("&#12345678; &#1114112; &#xD800; &#; &#x;", None),
            ("&nbsp; &unknown; & alone", None),
            ("&#x10FFFF;", Some("\u{10FFFF}")),
        ] {
            assert_eq!(entities_decoded(text).as_deref(), read, "{text}");
        }
        assert_eq!(percent_decoded("a%41b%2"), Some("aAb%2".to_owned()));
        assert_eq!(percent_decoded("100% sure"), None);
        assert_eq!(percent_decoded("%FF"), Some("\u{FFFD}".to_owned()));
        assert!(web_readings("plain text").is_empty());
    }

    #[test]
    fn text_that_only_looks_encoded_reads_as_itself() {
        // A bare ampersand, an unknown reference, a stray percent and a reference past the
        // last character: nothing is read into a credential, and nothing panics.
        for text in [
            "Tom & Jerry &unknown; 100% done, 50%off &#xZZ; &#1114112; &#; &# %",
            "&amp;&amp;&amp;%%%%2",
            "",
        ] {
            assert_eq!(decoded_kind(None, text), None, "{text}");
            assert_eq!(token_kind_as_read(text), None, "{text}");
        }
    }
}
