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
    /// The name's own letters.
    own: Vec<Spelled>,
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
            own: letters[start..end]
                .iter()
                .copied()
                .map(Spelled::Own)
                .collect(),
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

/// The long s and the Kelvin sign, which stand for one plain letter each. macOS's sandbox reads the first
/// in Claude Code's rules as `s` (the merge queue's run of 2026-12-28), so a glob with one is the plain
/// glob again, and [`as_globs`] writes none. The second folds by the same tables, its lower case alone
/// being `k`; `tools/seatbelt-case.sh` asks a real chat about both.
const READ_AS_PLAIN: [char; 2] = ['\u{17F}', '\u{212A}'];

/// The most globs [`as_globs`] writes for one plain name. A held name has at most a handful of letters
/// with another character, and those spelled with the fewest such characters come first.
const MOST_GLOBS: usize = 15;

/// The same for a name with letters past ASCII of its own, each of which has two spellings or more. The
/// names purlis holds have none, so this is for a path a person named.
const MOST_GLOBS_PAST_ASCII: usize = 128;

/// **The glob tail `name` under its spellings that have a character past ASCII**, for a rule that is
/// a glob, which has no alternation: a glob for each but those with one of [`READ_AS_PLAIN`], the ones
/// with the fewest such characters first, and no more than [`MOST_GLOBS`] or [`MOST_GLOBS_PAST_ASCII`].
/// **Each is one spelling of the whole name and nothing wider**: with its characters past ASCII read as
/// the letters the disk takes them for, it is the name again. So a matcher that folds them itself
/// holds no more by it than by the name. A plain name with no such letter has none. A name with
/// letters past ASCII of its own has one for its own letters too, each accent apart. Accents in
/// another order are not among them ([`as_regex`]), nor is another spelling of a letter repeated so
/// often that it has too many ([`MOST_WAYS`]).
pub(crate) fn as_globs(name: &str) -> Vec<String> {
    let most = if name.is_ascii() {
        MOST_GLOBS
    } else {
        MOST_GLOBS_PAST_ASCII
    };
    let plainly = |way: &&Vec<Spelled>| {
        !way.iter()
            .any(|it| matches!(it, Spelled::TakenFor(c) if READ_AS_PLAIN.contains(c)))
    };
    // Each spelling so far, by how many characters in it stand for others.
    let mut spelled: Vec<(usize, String)> = vec![(0, String::new())];
    for stretch in stretches(name) {
        let own = [stretch.own];
        let ways = stretch.ways.as_deref().unwrap_or(&own);
        spelled = spelled
            .iter()
            .flat_map(|(past, before)| {
                ways.iter().filter(plainly).map(move |way| {
                    let more = way.iter().filter(|it| matches!(it, Spelled::TakenFor(_)));
                    (past + more.count(), format!("{before}{}", written(way)))
                })
            })
            .collect();
        spelled.sort_by_key(|(past, _)| *past);
        // One more than are written: a plain name's own letters are left out below.
        spelled.truncate(most + 1);
    }
    spelled
        .into_iter()
        .filter(|(past, _)| *past > 0 || !name.is_ascii())
        .map(|(_, glob)| glob)
        .take(most)
        .collect()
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
        assert_eq!(as_globs(&name), Vec::<String>::new(), "in globs");
    }

    /// A plain name's globs are its spellings with a character past ASCII, each of the whole name and
    /// with nothing in it that matches another name.
    #[test]
    fn a_names_globs_are_its_whole_spellings_and_no_wider() {
        let globs: BTreeSet<String> = as_globs("fi.ssh").into_iter().collect();
        let wanted = [
            "\u{FB01}.[sS][sS][hH]",
            "[fF][iI].\u{DF}[hH]",
            "[fF][iI].\u{1E9E}[hH]",
            "\u{FB01}.\u{DF}[hH]",
            "\u{FB01}.\u{1E9E}[hH]",
        ];
        assert_eq!(globs, wanted.map(str::to_owned).into());
        assert_eq!(as_globs("*fi"), ["*\u{FB01}"], "a pattern's own star stays");
        // Every other character for these is read as the plain letter.
        assert_eq!(as_globs("disk.lock"), Vec::<String>::new());
        assert_eq!(as_globs("README.md"), Vec::<String>::new());
    }

    /// However many letters of a name have another character, its globs are few, and those with one
    /// such character come first.
    #[test]
    fn a_name_with_many_spellings_has_no_more_than_the_most_globs() {
        let globs = as_globs("fifififififi");
        assert_eq!(globs.len(), super::MOST_GLOBS);
        let past: Vec<usize> = globs
            .iter()
            .map(|glob| glob.chars().filter(|c| !c.is_ascii()).count())
            .collect();
        assert_eq!(past[..6], [1; 6], "{globs:?}");
        assert!(past[6..].iter().all(|count| *count == 2), "{globs:?}");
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
