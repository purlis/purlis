// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::without_absolute;

fn assert_said(texts: &[(&str, &str)]) {
    for (text, said) in texts {
        assert_eq!(without_absolute(text, "[path]"), *said, "{text}");
    }
}

#[test]
fn a_path_whose_names_hold_spaces_goes_whole() {
    assert_said(&[
        (
            "cannot open /Users/me/Library/Application Support/Acme/x.db",
            "cannot open [path]",
        ),
        (
            "open /Users/me/My  Client   Work/plan v2.txt: No such file or directory (os error 2)",
            "open [path]: No such file or directory (os error 2)",
        ),
        (
            "failed on /home/me/Acme Corp/q3 numbers.csv (os error 13)",
            "failed on [path] (os error 13)",
        ),
        (
            "read ~/Documents/Acme (old)/notes, final/a [1].md",
            "read [path]",
        ),
        ("read ~me/Acme Corp/x", "read [path]"),
        (
            "read $HOME/Acme Corp/x and ${HOME}/Beta Co/y",
            "read [path] [path]",
        ),
        (r"read %USERPROFILE%\Acme Corp\x", "read [path]"),
        (
            r"cannot create C:\Users\Jane Doe\Acme Corp\x.db: Access is denied. (os error 5)",
            "cannot create [path]: Access is denied. (os error 5)",
        ),
        (
            "cannot create C:/Users/Jane Doe/Acme Corp/x.db",
            "cannot create [path]",
        ),
        (
            r"no share \\fileserver\Acme Corp\Jane Doe\x.xlsx",
            "no share [path]",
        ),
        (r"no \\?\C:\Users\Jane Doe\x y", "no [path]"),
        (r"no \Users\Jane Doe\x y", "no [path]"),
        ("bad file:///Users/me/Acme Corp/x.html", "bad file:[path]"),
        ("bad file://fileserver/Acme Corp/x.html", "bad file:[path]"),
        (
            "bad \"file:///Users/me/Acme Corp/x.html\" here",
            "bad \"file:[path]\" here",
        ),
    ]);
}

#[test]
fn a_quoted_or_bracketed_path_ends_where_it_is_closed() {
    assert_said(&[
        (
            "rename '/a b/c d' to '/e f/g' failed",
            "rename '[path]' to '[path]' failed",
        ),
        (
            "open \"/Users/me/Acme Corp/x\": denied",
            "open \"[path]\": denied",
        ),
        (
            r#"Io { path: "C:\\Users\\Jane Doe\\a b", code: 5 }"#,
            r#"Io { path: "[path]", code: 5 }"#,
        ),
        ("`/Users/me/a b` isn't a folder", "`[path]` isn't a folder"),
        (
            "'/Users/me/Bob's Files/x y' is locked",
            "'[path]' is locked",
        ),
        ("'/Users/me/James' Files/x' is locked", "'[path]' is locked"),
        (
            "'/Users/me/the kids' photos' is locked",
            "'[path]' is locked",
        ),
        (
            "\"/Users/me/the \"new\" plan/x\" is locked",
            "\"[path]\" is locked",
        ),
        (
            "stopped (/Users/me/Acme (old) files/x) early",
            "stopped ([path]) early",
        ),
        (
            "see [log](/Users/me/a b/log.txt) now",
            "see [log]([path]) now",
        ),
        ("at </tmp/a b> now", "at <[path]> now"),
        (
            "'/Users/me/a b' and src/plane.rs:3 disagree",
            "'[path]' and src/plane.rs:3 disagree",
        ),
    ]);
}

#[test]
fn where_the_end_cannot_be_known_the_rest_of_the_line_goes() {
    assert_said(&[
        ("I ran /Users/me/a b and it failed", "I ran [path]"),
        (
            "open /Users/me/Re: Acme/x.db: denied",
            "open [path]: denied",
        ),
        (
            "open /Users/me/x\nthen src/plane.rs:3 said no",
            "open [path]\nthen src/plane.rs:3 said no",
        ),
        ("open /a b/c\r\nnext line", "open [path]\r\nnext line"),
    ]);
}

#[test]
fn the_words_before_a_path_and_source_positions_stay() {
    assert_said(&[
        (
            "could not read /Users/me/a b/c at src/plane.rs:3:5",
            "could not read [path] at src/plane.rs:3:5",
        ),
        (
            "could not read /a/b: see src/plane.rs:3",
            "could not read [path]: see src/plane.rs:3",
        ),
        (
            "index 3 / 4 of and/or src/a b.rs",
            "index 3 / 4 of and/or src/a b.rs",
        ),
        (
            "GET https://example.com/a/b failed with 500",
            "GET https:[path] failed with 500",
        ),
        ("…/src/plane.rs:3", "…/src/plane.rs:3"),
    ]);
}

#[test]
fn a_path_longer_than_it_is_read_takes_the_rest_of_its_line() {
    let text = format!("at /a {}secret\nnext", "b c/".repeat(3_000));
    assert_eq!(without_absolute(&text, "[path]"), "at [path]\nnext");
}

/// Reading each of these once takes a moment; reading a line again for each path in it takes
/// minutes.
#[test]
fn a_long_text_costs_in_proportion_to_its_length() {
    for unit in [
        "(/a ",
        "'/a ",
        "/a: ",
        "/a: b/c ",
        "/a b: c/d ",
        "'/a' b' ",
        "(/a b) c) ",
        ": x",
        " at ",
        "/a/",
        " /",
        "'",
    ] {
        let text = format!("/x {}", unit.repeat(50_000));
        let begun = std::time::Instant::now();
        let _ = without_absolute(&text, "[path]");
        assert!(
            begun.elapsed().as_secs() < 30,
            "{unit:?}: {:?}",
            begun.elapsed()
        );
    }
}
