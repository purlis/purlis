// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A name as a case-folding disk compares it: the one fold every check of a denied name by
//! name uses, so none of them reads a name the disk would take for another as a third.

use std::collections::HashMap;
use std::sync::LazyLock;

use unicode_normalization::UnicodeNormalization as _;

/// `name` as a case-folding APFS volume compares it. APFS compares names in one canonical form,
/// so the name is decomposed first (`é` written whole and written as `e` with its accent
/// are one name there), and each character is then taken to its lower case, its upper case and
/// its lower case again. A character whose lower case alone is not the disk's fold (one with no
/// lower case of its own, or whose upper case is two letters) comes out as the letters the disk
/// takes it for. The dotless `ı` is kept as it is, as the disk keeps it: its upper case is a
/// plain `I`, but no such disk takes it for `i`.
///
/// A name of plain ASCII is lower-cased and nothing more, which is what all of this comes to
/// for it.
///
/// **APFS only.** HFS+ also passes over a few characters no one sees (U+200B to U+200F, U+202A
/// to U+202E, U+206A to U+206F, U+FEFF) and folds by an older table; APFS keeps those as part
/// of the name, as this does.
pub fn folded(name: &str) -> String {
    #[cfg(test)]
    MADE.with(|made| made.set(made.get() + 1));
    if name.is_ascii() {
        return name.to_ascii_lowercase();
    }
    name.nfd()
        .flat_map(|c| {
            let kept = (c == DOTLESS_I).then_some(c);
            let folded: Vec<char> = kept.map_or_else(
                || {
                    c.to_lowercase()
                        .flat_map(char::to_uppercase)
                        .flat_map(char::to_lowercase)
                        .collect()
                },
                |c| vec![c],
            );
            folded
        })
        .nfd()
        .collect()
}

/// `ı`, which a case-folding disk keeps apart from `i` though its upper case is `I`.
const DOTLESS_I: char = '\u{131}';

/// Every character past ASCII that a case-folding disk takes for plain letters, by the letters
/// ([`folded`]): what a rule that holds a plain name must match beside the letters themselves.
/// `every_character_taken_for_plain_letters_is_listed` holds it to the fold, over the first plane, which
/// is what the disk was asked about. The fold also takes U+1DF95 for `ss`, from the newest Unicode table;
/// APFS does not, so no rule lists it.
const PAST_ASCII: [(&str, &[char]); 9] = [
    ("s", &['\u{17F}']),
    ("k", &['\u{212A}']),
    ("ss", &['\u{DF}', '\u{1E9E}']),
    ("st", &['\u{FB05}', '\u{FB06}']),
    ("ff", &['\u{FB00}']),
    ("fi", &['\u{FB01}']),
    ("fl", &['\u{FB02}']),
    ("ffi", &['\u{FB03}']),
    ("ffl", &['\u{FB04}']),
];

/// Characters by the first of what each folds to, each with its whole fold.
type TakenFor = HashMap<char, Vec<(Vec<char>, char)>>;

/// The characters whose fold holds one past ASCII and is not the character itself: read only for
/// a name that is not plain ASCII, so made on first use.
static TAKEN_FOR: LazyLock<TakenFor> = LazyLock::new(|| {
    let mut out = TakenFor::new();
    // The planes that hold letters with a case or an accent, and the few ideographs with another
    // form; the ideographs between them fold to themselves.
    for c in ('\u{80}'..='\u{33FF}')
        .chain('\u{A000}'..='\u{1FFFF}')
        .chain('\u{2F800}'..='\u{2FA1F}')
    {
        let fold: Vec<char> = folded(c.encode_utf8(&mut [0; 4])).chars().collect();
        if fold != [c] && !fold.iter().all(char::is_ascii) {
            out.entry(fold[0]).or_default().push((fold, c));
        }
    }
    out
});

/// One character of a spelling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Spelled {
    /// A character of the folded name, in either case where it is an ASCII letter.
    Own(char),
    /// A character the disk takes for one or more of the name's.
    TakenFor(char),
}

impl Spelled {
    /// As a pattern writes it: an ASCII letter as a class of both its cases.
    fn written(self) -> String {
        match self {
            Self::Own(c) if c.is_ascii_alphabetic() => {
                format!("[{}{}]", c.to_ascii_lowercase(), c.to_ascii_uppercase())
            }
            Self::Own(c) | Self::TakenFor(c) => c.to_string(),
        }
    }
}

/// A part of a name that is spelled by itself: no character stands for letters on both sides of
/// its edges.
struct Stretch {
    /// Each way to spell it, the name's own first; `None` where they are more than
    /// [`MOST_WAYS`].
    ways: Option<Vec<Vec<Spelled>>>,
    /// Every character any way holds.
    any: Vec<Spelled>,
}

/// The most ways one [`Stretch`] is written out in. Only a letter repeated many times has more
/// (`sssss`), and a rule for it matches any run of its characters: a little more than the disk
/// takes for the name, never less.
const MOST_WAYS: usize = 32;

/// `name` as the stretches a case-folding disk compares, each with every way to spell it.
fn stretches(name: &str) -> Vec<Stretch> {
    let letters: Vec<char> = folded(name).chars().collect();
    // What may stand at each place: how many letters it stands for, and the character.
    let others: Vec<Vec<(usize, char)>> = (0..letters.len())
        .map(|at| taken_for(&letters[at..], !name.is_ascii()))
        .collect();
    let mut out = Vec::new();
    let mut start = 0;
    while start < letters.len() {
        let mut end = start + 1;
        let mut at = start;
        let mut any: Vec<Spelled> = Vec::new();
        while at < end {
            let here = &others[at];
            end = here
                .iter()
                .map(|(length, _)| at + length)
                .fold(end, usize::max);
            for one in std::iter::once(Spelled::Own(letters[at]))
                .chain(here.iter().map(|(_, c)| Spelled::TakenFor(*c)))
            {
                if !any.contains(&one) {
                    any.push(one);
                }
            }
            at += 1;
        }
        out.push(Stretch {
            ways: ways(&letters[start..end], &others[start..end]),
            any,
        });
        start = end;
    }
    out
}

/// Each character the disk takes for the letters `rest` begins with, and for how many of them.
/// `past_ascii` is whether the name has letters past ASCII, whose own cases are looked up too.
fn taken_for(rest: &[char], past_ascii: bool) -> Vec<(usize, char)> {
    let mut found: Vec<(usize, char)> = PAST_ASCII
        .iter()
        .filter(|(letters, _)| {
            rest.len() >= letters.len() && letters.chars().zip(rest).all(|(one, own)| one == *own)
        })
        .flat_map(|(letters, chars)| chars.iter().map(|c| (letters.len(), *c)))
        .collect();
    if past_ascii && let Some(more) = rest.first().and_then(|first| TAKEN_FOR.get(first)) {
        found.extend(
            more.iter()
                .filter(|(letters, _)| rest.starts_with(letters))
                .map(|(letters, c)| (letters.len(), *c)),
        );
    }
    found
}

/// Every way to spell `letters`, the letters themselves first, where `others` is what may stand at
/// each ([`taken_for`]); `None` past [`MOST_WAYS`].
fn ways(letters: &[char], others: &[Vec<(usize, char)>]) -> Option<Vec<Vec<Spelled>>> {
    // The ways to spell what is left from each place, filled from the last back.
    let mut from: Vec<Vec<Vec<Spelled>>> = vec![Vec::new(); letters.len() + 1];
    from[letters.len()].push(Vec::new());
    for at in (0..letters.len()).rev() {
        let here = std::iter::once((1, Spelled::Own(letters[at]))).chain(
            others[at]
                .iter()
                .map(|(length, c)| (*length, Spelled::TakenFor(*c))),
        );
        let mut out = Vec::new();
        for (length, one) in here {
            for rest in &from[at + length] {
                out.push(std::iter::once(one).chain(rest.iter().copied()).collect());
            }
        }
        if out.len() > MOST_WAYS {
            return None;
        }
        from[at] = out;
    }
    Some(from.swap_remove(0))
}

/// `spelled`, as a pattern writes it.
fn written(spelled: &[Spelled]) -> String {
    spelled.iter().map(|one| one.written()).collect()
}

/// **`letters`, a run of letters with nothing in it a pattern reads as its own, as a regular
/// expression for the names a case-folding disk takes for it** ([`folded`]). Each character past
/// ASCII stands as itself in an alternation, never in a class: macOS reads a class by bytes.
///
/// **But for one kind**: a letter with two accents or more is matched with them in Unicode's
/// canonical order, written whole or apart, and not in another order (`ê` and a dot below, for
/// `ệ`), which the disk takes for the same name.
pub(crate) fn as_regex(letters: &str) -> String {
    stretches(letters)
        .iter()
        .map(|stretch| match stretch.ways.as_deref() {
            Some([only]) => written(only),
            Some(ways) => {
                let ways: Vec<String> = ways.iter().map(|way| written(way)).collect();
                format!("({})", ways.join("|"))
            }
            None => {
                let any: Vec<String> = stretch.any.iter().map(|one| one.written()).collect();
                format!("({})+", any.join("|"))
            }
        })
        .collect()
}

/// **The glob tail `name` under every spelling that has a character past ASCII**, for a rule that
/// is a glob, which has no alternation. One glob for each such character that may stand in it, by the
/// first one a spelling has: what is before it in plain letters, each a class of both its cases, and
/// after it `*` wherever such a character may stand again. So there are as many as there are such
/// characters, not as many as there are spellings, and a few hold a little more than the disk
/// takes for the name, but only names with such a character. A plain name with none has no glob, and
/// a name with letters past ASCII of its own has one more, for its own letters with each accent
/// apart. Accents in another order are not among them ([`as_regex`]).
pub(crate) fn as_globs(name: &str) -> Vec<String> {
    let push = |out: &mut String, part: &str| {
        // Never two `*` together, which would match across folders.
        if !(part == "*" && out.ends_with('*')) {
            out.push_str(part);
        }
    };
    let stretches = stretches(name);
    let mut out = Vec::new();
    let mut before = String::new();
    for (at, stretch) in stretches.iter().enumerate() {
        let past = |way: &&Vec<Spelled>| way.iter().any(|it| matches!(it, Spelled::TakenFor(_)));
        let here: Vec<Vec<String>> = match &stretch.ways {
            Some(ways) => ways
                .iter()
                .filter(past)
                .map(|it| vec![written(it)])
                .collect(),
            None => stretch
                .any
                .iter()
                .filter(|it| matches!(it, Spelled::TakenFor(_)))
                .map(|it| vec!["*".to_owned(), it.written(), "*".to_owned()])
                .collect(),
        };
        for parts in here {
            let mut glob = before.clone();
            for part in &parts {
                push(&mut glob, part);
            }
            for after in &stretches[at + 1..] {
                match after.ways.as_deref() {
                    Some([only]) => push(&mut glob, &written(only)),
                    _ => push(&mut glob, "*"),
                }
            }
            out.push(glob);
        }
        match stretch.ways.as_deref() {
            // The name's own letters come first.
            Some([own, ..]) => push(&mut before, &written(own)),
            _ => push(&mut before, "*"),
        }
    }
    if !name.is_ascii() {
        out.push(before);
    }
    out
}

#[cfg(test)]
thread_local! {
    /// How many names [`folded`] has folded on this thread.
    static MADE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many names [`folded`] has folded on this thread: what a test of a check's cost reads.
#[cfg(test)]
pub(crate) fn folds_made() -> usize {
    MADE.with(std::cell::Cell::get)
}

/// Characters a case-folding disk takes for plain letters, written out by hand rather than read
/// from the case tables [`folded`] reads, so a test of a check by name tries what that fold may
/// miss: each pair is letters and a character APFS finds a file of those letters by, as asked of
/// the disk itself (`every_spelling_the_tests_try_is_what_the_disk_says`).
#[cfg(test)]
const ALIKE: &[(&str, char)] = &[
    ("s", '\u{17F}'),   // ſ, the long s
    ("k", '\u{212A}'),  // the Kelvin sign
    ("ss", '\u{DF}'),   // ß
    ("ss", '\u{1E9E}'), // ẞ
    ("ff", '\u{FB00}'), // ﬀ
    ("fi", '\u{FB01}'), // ﬁ
    ("fl", '\u{FB02}'), // ﬂ
    ("ffi", '\u{FB03}'),
    ("ffl", '\u{FB04}'),
    ("st", '\u{FB05}'), // long s and t
    ("st", '\u{FB06}'), // ﬆ
];

/// Spellings a case-folding disk keeps apart from plain letters, though a fold made of case
/// mappings alone could take them for those letters: letters, and a character that is another
/// name on the disk.
#[cfg(test)]
pub(crate) const APART: &[(&str, char)] = &[
    ("i", '\u{131}'), // ı, the dotless i: its upper case is I, but the disk keeps it
];

/// `name` with one of its letters, or two that run together, spelled each other way a disk that
/// folds case takes them ([`ALIKE`]), one spelling at a time; and, for a name with an accented
/// letter, the name with every such letter written whole and written as a letter and its accent.
#[cfg(test)]
pub(crate) fn spelled_alike(name: &str) -> Vec<String> {
    let lower = name.to_ascii_lowercase();
    let mut out = Vec::new();
    for (letters, one) in ALIKE {
        let mut from = 0;
        while let Some(found) = lower[from..].find(letters) {
            let at = from + found;
            out.push(format!(
                "{}{one}{}",
                &name[..at],
                &name[at + letters.len()..]
            ));
            from = at + 1;
        }
    }
    let whole: String = name.nfc().collect();
    let apart: String = name.nfd().collect();
    out.extend([whole, apart].into_iter().filter(|it| it != name));
    out
}

/// `name` with one of its letters spelled as a character the disk keeps apart from it
/// ([`APART`]): a name that is not the name's own on the disk, for a test that a check by name
/// takes nothing more than the disk does.
#[cfg(test)]
pub(crate) fn spelled_apart(name: &str) -> Vec<String> {
    let lower = name.to_ascii_lowercase();
    let mut out = Vec::new();
    for (letters, one) in APART {
        if let Some(at) = lower.find(letters) {
            out.push(format!(
                "{}{one}{}",
                &name[..at],
                &name[at + letters.len()..]
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{ALIKE, APART, PAST_ASCII, as_globs, as_regex, folded, spelled_alike};
    use std::collections::BTreeSet;
    use unicode_normalization::UnicodeNormalization as _;

    /// Every character of Unicode's first plane, but the two no file name holds and the one
    /// that names the folder itself.
    fn every_character() -> impl Iterator<Item = char> {
        (0..=0xFFFF)
            .filter_map(char::from_u32)
            .filter(|c| !matches!(c, '\0' | '/' | '.'))
    }

    /// A folder on a volume that folds case, or `None` where this one does not.
    fn a_folding_folder() -> Option<tempfile::TempDir> {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a"), "a").unwrap();
        let folds = dir.path().join("A").exists();
        std::fs::remove_file(dir.path().join("a")).unwrap();
        folds.then_some(dir)
    }

    /// Asked of the disk itself, both ways: on a volume that folds case, every one-character
    /// name the disk finds as a file of plain letters is folded to that file's name, and every
    /// one the fold takes to plain letters is found as that file. Where the volume does not
    /// fold case, there is nothing to ask.
    #[test]
    fn the_fold_takes_a_name_to_plain_letters_exactly_where_the_disk_does() {
        let Some(dir) = a_folding_folder() else {
            return;
        };
        // Every name of one or two plain letters, whatever the fold says, and each longer one
        // the fold gives.
        let letters = || (b'a'..=b'z').map(char::from);
        let plain = |name: &str| !name.is_empty() && name.bytes().all(|b| b.is_ascii_lowercase());
        let names: BTreeSet<String> = letters()
            .map(String::from)
            .chain(letters().flat_map(|one| letters().map(move |two| format!("{one}{two}"))))
            .chain(
                every_character()
                    .map(|c| folded(&c.to_string()))
                    .filter(|name| plain(name)),
            )
            .collect();
        for name in &names {
            std::fs::write(dir.path().join(name), name).unwrap();
        }
        let mut under = Vec::new();
        let mut over = Vec::new();
        for c in every_character() {
            let spelled = c.to_string();
            let ours = folded(&spelled);
            match std::fs::read_to_string(dir.path().join(&spelled)) {
                Ok(found) if found != ours => {
                    under.push(format!("U+{:04X} is {found:?} on disk", u32::from(c)));
                }
                Err(_) if plain(&ours) => {
                    over.push(format!("U+{:04X} is no {ours:?} on disk", u32::from(c)));
                }
                _ => {}
            }
        }
        assert_eq!((under, over), (Vec::<String>::new(), Vec::<String>::new()));
    }

    /// The spellings the tests try, alike and apart, are what the disk says they are, where the
    /// volume folds case.
    #[test]
    fn every_spelling_the_tests_try_is_what_the_disk_says() {
        let Some(dir) = a_folding_folder() else {
            return;
        };
        for (letters, _) in ALIKE.iter().chain(APART) {
            std::fs::write(dir.path().join(letters), letters).unwrap();
        }
        for (letters, one) in ALIKE {
            let found = std::fs::read_to_string(dir.path().join(one.to_string()));
            assert_eq!(found.ok().as_deref(), Some(*letters), "{one}");
        }
        for (_, one) in APART {
            assert!(!dir.path().join(one.to_string()).exists(), "{one}");
        }
        // A letter and its accent, written whole and written apart, are one name.
        std::fs::write(dir.path().join("caf\u{e9}"), "whole").unwrap();
        let found = std::fs::read_to_string(dir.path().join("cafe\u{301}"));
        assert_eq!(found.ok().as_deref(), Some("whole"));
    }

    /// The list a rule for a plain name is written from has every character of the first plane that
    /// the fold takes for plain letters, and no other.
    #[test]
    fn every_character_taken_for_plain_letters_is_listed() {
        let listed: BTreeSet<(String, char)> = PAST_ASCII
            .iter()
            .flat_map(|(letters, chars)| chars.iter().map(|c| ((*letters).to_owned(), *c)))
            .collect();
        let found: BTreeSet<(String, char)> = every_character()
            .filter(|c| !c.is_ascii())
            .map(|c| (folded(&c.to_string()), c))
            .filter(|(fold, _)| fold.bytes().all(|b| b.is_ascii_alphabetic()))
            .collect();
        assert_eq!(listed, found);
    }

    /// A letter repeated many times has too many spellings to write out: the rule for it stays
    /// short, and still matches each.
    #[test]
    fn a_letter_repeated_many_times_is_still_matched_by_a_short_rule() {
        let name = "s".repeat(200);
        let rule = as_regex(&name);
        assert!(rule.len() < 100, "{rule}");
        let rule = regex::Regex::new(&format!("^{rule}$")).unwrap();
        for spelled in [name.clone(), "\u{DF}".repeat(100), "\u{17F}S".repeat(100)] {
            assert!(rule.is_match(&spelled), "{spelled}");
        }
        assert_eq!(
            as_globs(&name),
            ["*\u{17F}*", "*\u{DF}*", "*\u{1E9E}*"],
            "in globs"
        );
    }

    /// A name's globs are one for each character past ASCII that may stand in it, each with that
    /// character in it, so none holds the name in plain letters.
    #[test]
    fn a_name_has_one_glob_for_each_character_past_ascii_that_may_stand_in_it() {
        assert_eq!(
            as_globs("disk.lock"),
            [
                "[dD][iI]\u{17F}*.[lL][oO][cC]*",
                "[dD][iI][sS]\u{212A}.[lL][oO][cC]*",
                "[dD][iI][sS][kK].[lL][oO][cC]\u{212A}",
            ]
        );
        assert_eq!(as_globs("*k"), ["*\u{212A}"]);
        assert_eq!(as_globs("README.md"), Vec::<String>::new());
    }

    /// A name with letters past ASCII of its own has a glob for its own letters too, each accent
    /// apart and each plain letter in either case.
    #[test]
    fn a_name_with_letters_past_ascii_has_a_glob_for_its_own_letters() {
        let globs = as_globs("caf\u{e9}");
        for held in [
            "[cC][aA][fF]\u{c9}",
            "[cC][aA][fF]\u{e9}",
            "[cC][aA][fF][eE]\u{301}",
        ] {
            assert!(globs.contains(&held.to_owned()), "{held}: {globs:?}");
        }
        let globs = as_globs("\u{d8}re");
        for held in ["\u{d8}[rR][eE]", "\u{f8}[rR][eE]"] {
            assert!(globs.contains(&held.to_owned()), "{held}: {globs:?}");
        }
    }

    /// A letter with two accents is matched whole, in part and apart, in the canonical order;
    /// another order is the limit [`as_regex`] names.
    #[test]
    fn a_letter_with_two_accents_is_matched_in_the_canonical_order() {
        let rule = regex::Regex::new(&format!("^{}$", as_regex("\u{1ec7}"))).unwrap();
        for held in [
            "\u{1ec7}",
            "\u{1ec6}",
            "\u{1eb9}\u{302}",
            "\u{1eb8}\u{302}",
            "e\u{323}\u{302}",
            "E\u{323}\u{302}",
        ] {
            assert!(rule.is_match(held), "{}", held.escape_unicode());
        }
        let reordered = "\u{ea}\u{323}";
        assert_eq!(folded(reordered), folded("\u{1ec7}"), "one name on disk");
        assert!(!rule.is_match(reordered), "no limit now: correct its doc");
    }

    #[test]
    fn plain_names_fold_to_their_lower_case() {
        assert_eq!(folded("Purlis.TOML"), "purlis.toml");
        assert_eq!(folded("/Users/Dev/.SSH"), "/users/dev/.ssh");
    }

    /// Written out, not read from any case table: what the disk was found to say.
    #[test]
    fn the_fold_says_what_the_disk_says_of_each_letter_the_tables_disagree_on() {
        // Taken for plain letters.
        for (spelled, plain) in [
            ("\u{17F}", "s"),
            ("\u{212A}", "k"),
            ("\u{DF}", "ss"),
            ("\u{1E9E}", "ss"),
            ("\u{FB03}", "ffi"),
            ("\u{3A3}", "\u{3C3}"),
            ("\u{3C2}", "\u{3C3}"),
        ] {
            assert_eq!(
                folded(spelled),
                folded(plain),
                "{}",
                spelled.escape_unicode()
            );
        }
        // Kept apart: the dotless i, and the dotted capital I, which is an i with its dot.
        assert_ne!(folded("\u{131}"), folded("i"));
        assert_ne!(folded("\u{130}"), folded("i"));
        assert_eq!(folded("\u{130}"), folded("i\u{307}"));
    }

    /// A name with an accented letter is one name, however the letter is written: whole, or as
    /// a letter and its accent, in either case.
    #[test]
    fn a_letter_and_its_accent_written_whole_or_apart_fold_alike() {
        for (one, other) in [
            ("caf\u{e9}", "cafe\u{301}"),
            ("CAF\u{c9}", "cafe\u{301}"),
            ("\u{212B}ngstr\u{f6}m", "a\u{30a}ngstro\u{308}m"),
            ("\u{1E9B}", "s\u{307}"),
        ] {
            assert_eq!(folded(one), folded(other), "{}", one.escape_unicode());
        }
    }

    /// The spellings the tests try never come from the fold they test.
    #[test]
    fn a_name_is_spelled_alike_with_each_other_letter_and_in_each_form() {
        let spelled = spelled_alike("Session");
        assert!(spelled.contains(&"Se\u{17F}sion".to_owned()));
        assert!(spelled.contains(&"Se\u{DF}ion".to_owned()));
        let accented: String = "caf\u{e9}".nfd().collect();
        assert!(spelled_alike("caf\u{e9}").contains(&accented));
    }
}
