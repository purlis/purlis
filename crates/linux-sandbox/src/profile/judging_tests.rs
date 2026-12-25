// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The indexed judging decides what the plain one does, and fast** (#10414): every answer of
//! [`Profile::allows`] beside [`Profile::allows_in_turn`]'s, which reads each rule in turn. The
//! profiles purlis itself compiles are held to the same in purlis-core
//! (`sandbox::judging_tests`).

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::{FileOp, Kind, Op, Profile, Remote};

const FILE_OPS: [FileOp; 7] = [
    FileOp::ReadData,
    FileOp::ReadMetadata,
    FileOp::WriteData,
    FileOp::Create,
    FileOp::Unlink,
    FileOp::Mode,
    FileOp::Times,
];

const KINDS: [Kind; 3] = [Kind::Regular, Kind::Directory, Kind::Symlink];

/// How many answers of `profile` were compared over `paths`, each the same both ways; and how
/// many of them allowed.
fn compared(profile: &Profile, paths: &[PathBuf]) -> (usize, usize) {
    let (mut all, mut allowed) = (0, 0);
    for path in paths {
        for what in FILE_OPS {
            for kind in KINDS {
                let op = Op::File { what, path, kind };
                let plain = profile.allows_in_turn(&op);
                assert_eq!(
                    profile.allows(&op),
                    plain,
                    "{what:?} of {} as {kind:?}: reading each rule in turn says {plain}",
                    path.display()
                );
                all += 1;
                allowed += usize::from(plain);
            }
        }
        for op in [
            Op::Connect(Remote::Unix(Some(path))),
            Op::Connect(Remote::Unix(None)),
            Op::BindUnix(path),
        ] {
            assert_eq!(profile.allows(&op), profile.allows_in_turn(&op), "{op:?}");
        }
    }
    (all, allowed)
}

/// The network's rules are read through the same index: each connection is answered as by reading
/// them in turn, in every order of a few rules that overlap.
#[test]
fn a_connection_is_judged_as_by_reading_each_rule_in_turn() {
    let rules = [
        "(allow default)",
        "(deny network-outbound (remote ip \"localhost:*\"))",
        "(allow network-outbound (remote ip \"localhost:4100\"))",
        "(allow network-outbound (remote ip \"127.0.0.1:22\"))",
        "(deny network-outbound (require-all (socket-domain AF_INET6) (remote ip \"*:*\")))",
        "(deny network-outbound (remote unix-socket))",
        "(allow network-outbound (remote unix-socket (path-literal \"/run/a.sock\")))",
        "(deny network-outbound (remote unix-socket (path-regex \"^/run/\")))",
        "(allow network-bind (local unix-socket (path-literal \"/run/a.sock\")))",
        "(deny network-outbound)",
    ];
    let mut ops = vec![Op::Connect(Remote::Unix(None))];
    for path in ["/run/a.sock", "/run/b.sock", "/srv/a.sock"] {
        ops.push(Op::Connect(Remote::Unix(Some(Path::new(path)))));
        ops.push(Op::BindUnix(Path::new(path)));
    }
    for ip in [
        "127.0.0.1",
        "::1",
        "::ffff:127.0.0.1",
        "0.0.0.0",
        "192.0.2.7",
        "2001:db8::7",
    ] {
        for port in [22, 4100, 4101] {
            for here in [false, true] {
                let ip = ip.parse().expect("an address");
                ops.push(Op::Connect(Remote::Ip { ip, port, here }));
            }
        }
    }
    let mut numbers = Numbers(0x1041_4000_0000_0001);
    let (mut answers, mut allowed) = (0, 0);
    for _ in 0..400 {
        let text: Vec<&str> = (0..1 + numbers.below(6))
            .map(|_| numbers.one(&rules))
            .collect();
        let profile = Profile::parse(&text.join("\n")).expect("it reads");
        for op in &ops {
            let plain = profile.allows_in_turn(op);
            assert_eq!(profile.allows(op), plain, "{op:?} under {text:?}");
            answers += 1;
            allowed += usize::from(plain);
        }
    }
    assert!(
        allowed * 10 > answers && allowed * 10 < answers * 9,
        "{allowed} of {answers} allowed"
    );
}

/// The beginning of a pattern is read by `regex-syntax`, and says something of `regex` only while
/// both are the one parser.
#[test]
fn one_parser_reads_a_pattern_for_its_beginning_and_to_match_it() {
    let locked = include_str!("../../../../Cargo.lock");
    assert_eq!(locked.matches("name = \"regex-syntax\"\n").count(), 1);
}

/// Patterns a careless reading of a fixed beginning gets wrong: each matches a path that does not
/// begin with the letters it seems to begin with, or begins with fewer of them.
const AWKWARD: [&str; 26] = [
    "/w/held",
    "held",
    "^/w/a|/b/held$",
    "^/w/a|^/x/held$",
    "^(/w/a|/x)/held$",
    "^/w/ab?/held$",
    "^/w/ab*/held$",
    "^/w/ab{0,1}/held$",
    "^/w/a(b/)?held$",
    "^/w/a[b]?/held$",
    "^/?w/held",
    "(^/w/held|/x/a)",
    "^^/w/held",
    "(?i)^/w/held$",
    "^(?i:/W)/held$",
    "^/w/\\.a\\+b/held$",
    "^/w/\\d/held$",
    "^/w/\\x61/held$",
    "\\A/w/a/held\\z",
    "^",
    "$",
    "^$",
    "",
    "(?m)^/w/held$",
    "(?x) ^/w/ held # a note",
    "^/w/é/held$",
];

fn sbpl(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

/// The paths tried against [`AWKWARD`]: every short join of these parts.
fn awkward_paths() -> Vec<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let parts = [
        "w", "W", "x", "a", "ab", "abb", "b", "held", ".a+b", "1", "é",
    ];
    let mut paths: Vec<PathBuf> = [
        "/",
        "",
        "w/held",
        "held",
        "/w/\nheld",
        "/w\n/w/held",
        "/w/held/",
    ]
    .iter()
    .map(PathBuf::from)
    .collect();
    for one in parts {
        paths.push(format!("/{one}").into());
        for two in parts {
            paths.push(format!("/{one}/{two}").into());
            for three in parts {
                paths.push(format!("/{one}/{two}/{three}").into());
            }
        }
    }
    // A name that is not UTF-8 is judged by its text with the bytes replaced.
    paths.push(std::ffi::OsString::from_vec(b"/w/\xff/held".to_vec()).into());
    paths.push(std::ffi::OsString::from_vec(b"/w/held\xff".to_vec()).into());
    paths
}

#[test]
fn a_pattern_is_never_passed_over_where_it_could_match() {
    let paths = awkward_paths();
    for pattern in AWKWARD {
        let pattern = sbpl(pattern);
        for text in [
            format!("(allow file*)(deny file-write* (regex \"{pattern}\"))"),
            format!("(allow file-write* (regex \"{pattern}\"))"),
            format!(
                "(allow file*)(deny file-write* (require-all (regex \"{pattern}\") \
                 (require-not (subpath \"/w/a\"))))"
            ),
            format!(
                "(allow file*)(deny file-write* (require-all (vnode-type DIRECTORY) \
                 (require-not (regex \"{pattern}\"))))"
            ),
        ] {
            let profile = Profile::parse(&text).expect("it reads");
            compared(&profile, &paths);
        }
    }
}

/// A sequence of numbers that is the same on every run (xorshift), so a failure is repeated.
struct Numbers(u64);

impl Numbers {
    fn below(&mut self, most: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % most as u64).expect("small")
    }

    fn one<'a>(&mut self, of: &[&'a str]) -> &'a str {
        of[self.below(of.len())]
    }
}

fn a_filter(numbers: &mut Numbers, depth: usize) -> String {
    let path = |numbers: &mut Numbers| {
        let deep = numbers.below(3);
        let mut out = String::new();
        for _ in 0..=deep {
            let _ = write!(out, "/{}", numbers.one(&["w", "x", "a", "b", "held"]));
        }
        if numbers.below(12) == 0 {
            "/".to_owned()
        } else {
            out
        }
    };
    match numbers.below(if depth == 0 { 5 } else { 8 }) {
        0 => format!("(subpath \"{}\")", path(numbers)),
        1 => format!("(literal \"{}\")", path(numbers)),
        2 => format!("(regex \"{}\")", sbpl(numbers.one(&AWKWARD))),
        3 => format!("(regex \"^{}/(.*/)?held(/.*)?$\")", path(numbers)),
        4 => format!(
            "(vnode-type {})",
            numbers.one(&["DIRECTORY", "REGULAR-FILE"])
        ),
        5 => format!("(require-not {})", a_filter(numbers, depth - 1)),
        n => {
            let word = if n == 6 { "require-all" } else { "require-any" };
            let mut out = format!("({word}");
            for _ in 0..numbers.below(4) {
                let _ = write!(out, " {}", a_filter(numbers, depth - 1));
            }
            out.push(')');
            out
        }
    }
}

#[test]
fn rules_in_any_order_decide_as_when_each_is_read_in_turn() {
    let mut numbers = Numbers(0x1041_4104_0800_0001);
    let paths = awkward_paths();
    let (mut all, mut allowed) = (0, 0);
    for _ in 0..150 {
        let mut text = String::new();
        for _ in 0..2 + numbers.below(12) {
            let verdict = numbers.one(&["allow", "deny"]);
            let ops = numbers.one(&[
                "file*",
                "file-read*",
                "file-write*",
                "file-write* file-link",
                "file-write-create file-write-unlink",
                "file-write-data",
                "file-read* file-write*",
            ]);
            let _ = write!(text, "({verdict} {ops}");
            for _ in 0..numbers.below(4) {
                let _ = write!(text, " {}", a_filter(&mut numbers, 2));
            }
            text.push_str(")\n");
        }
        let profile = Profile::parse(&text).unwrap_or_else(|why| panic!("{why}: {text}"));
        let some: Vec<PathBuf> = (0..40)
            .map(|_| paths[numbers.below(paths.len())].clone())
            .collect();
        let (of, yes) = compared(&profile, &some);
        all += of;
        allowed += yes;
    }
    // Both answers are given often enough for the comparison to say something.
    assert!(
        allowed * 10 > all && allowed * 10 < all * 9,
        "{allowed} of {all} allowed"
    );
}

/// A profile of the size a chat with the toolchains preset has: 93 names held at any depth of 20
/// folders.
fn a_large_profile() -> String {
    let mut text =
        String::from("(version 1)\n(deny default)\n(allow file-read*)\n(allow file-write*");
    let folder = |n: usize| format!("/home/u/.local/share/purlis/cache-homes/0123456789/tool-{n}");
    for n in 0..20 {
        let _ = write!(text, "\n  (subpath \"{}\")", folder(n));
    }
    text.push_str(")\n");
    for n in 0..20 {
        for name in 0..93 {
            let _ = writeln!(
                text,
                "(deny file-write* file-link (regex \"^{}/(.*/)?\\\\.[hH][eE][lL][dD]{name}(/.*)?$\"))",
                sbpl(&folder(n).replace('.', "\\."))
            );
        }
    }
    text
}

/// How long each of `ops` takes `judge` at the median of several rounds.
fn each(ops: &[Op<'_>], judge: impl Fn(&Op<'_>) -> bool) -> Duration {
    let mut rounds: Vec<Duration> = (0..5)
        .map(|_| {
            let start = Instant::now();
            for op in ops {
                std::hint::black_box(judge(op));
            }
            start.elapsed()
        })
        .collect();
    rounds.sort();
    rounds[2] / u32::try_from(ops.len()).expect("few")
}

/// #10414: a judged write cost 12 to 45 ms, nearly all of it patterns that could not match. Held
/// as a ratio to reading each rule in turn, on the same machine at the same moment, so a slow
/// runner does not fail it. `--nocapture` prints both.
#[test]
fn a_write_is_judged_many_times_faster_than_by_reading_each_rule_in_turn() {
    let profile = Profile::parse(&a_large_profile()).expect("it reads");
    let paths: Vec<PathBuf> = (0..10)
        .map(|n| {
            Path::new("/home/u/.local/share/purlis/cache-homes/0123456789/tool-7")
                .join(format!("registry/src/index/a-crate-1.0.{n}/src/lib.rs"))
        })
        .collect();
    compared(&profile, &paths[..1]);
    let ops: Vec<Op<'_>> = paths
        .iter()
        .map(|path| Op::File {
            what: FileOp::Create,
            path,
            kind: Kind::Regular,
        })
        .collect();
    let plain = each(&ops, |op| profile.allows_in_turn(op));
    let indexed = each(&ops, |op| profile.allows(op));
    println!("one judged write: {plain:?} reading each rule in turn, {indexed:?} indexed");
    assert!(
        indexed * 20 < plain,
        "{indexed:?} beside {plain:?} reading each rule in turn"
    );
}
