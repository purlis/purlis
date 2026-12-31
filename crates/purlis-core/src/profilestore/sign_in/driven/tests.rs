// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

/// What Claude Code 2.1.314's `claude auth login` prints with its input a pipe, as its own code
/// writes it: the page, then the prompt for the code, with no line break after it.
const RECORDED: &str = include_str!("claude-2.1.314-login.txt");

fn recorded() -> &'static str {
    RECORDED.trim_end_matches('\n')
}

const PAGE: &str = "https://claude.ai/oauth/authorize?code=true&client_id=9d1c250a-e61b-44d9-88ed-\
                    5944d1962f5e&response_type=code&redirect_uri=https%3A%2F%2Fplatform.claude.com\
                    %2Foauth%2Fcode%2Fcallback&scope=user%3Ainference&state=recorded";

fn claude() -> Driven {
    Driven::of("claude", Instant::now()).expect("Claude Code's sign-in is driven")
}

/// A login asking for its code, as the recorded one does.
fn asking() -> Driven {
    let mut driven = claude();
    driven.read(recorded());
    driven
}

/// **Claude Code's own login asks for its page to be opened here, then for the code it shows**.
#[test]
fn claude_codes_login_opens_its_page_here_then_asks_for_the_code() {
    let mut driven = claude();

    assert_eq!(
        driven.read(recorded()),
        [
            Event::Open {
                url: PAGE.to_owned()
            },
            Event::AskCode
        ]
    );
}

/// What a login prints arrives in pieces, cut anywhere: the same events, once each.
#[test]
fn a_login_read_in_pieces_says_each_step_once() {
    let mut driven = claude();
    let mut said = Vec::new();
    for piece in recorded().as_bytes().chunks(7) {
        said.extend(driven.read(&String::from_utf8_lossy(piece)));
    }

    assert_eq!(
        said,
        [
            Event::Open {
                url: PAGE.to_owned()
            },
            Event::AskCode
        ]
    );
}

/// A page wrapped in a terminal's link (OSC 8), as Claude Code prints it to a terminal that
/// shows links, is the same page.
#[test]
fn a_page_in_a_terminals_link_is_the_same_page() {
    let mut driven = claude();
    let said = driven.read(&format!(
        "If the browser didn't open, visit: \u{1b}]8;;{PAGE}\u{7}\u{1b}[94m{PAGE}\u{1b}[39m\u{1b}]8;;\u{7}\n"
    ));

    assert_eq!(
        said,
        [Event::Open {
            url: PAGE.to_owned()
        }]
    );
}

/// What Claude Code 2.1.332's `claude auth login` prints with its input a pipe, as its own code
/// writes it (#7939): its page on a line of its own after `visit:`, then the prompt.
const RECORDED_2_1_332: &str = include_str!("claude-2.1.332-login.txt");

const PAGE_2_1_332: &str = "https://claude.com/cai/oauth/authorize?code=true&client_id=9d1c250a-\
                            e61b-44d9-88ed-5944d1962f5e&response_type=code&redirect_uri=https%3A%2F\
                            %2Fplatform.claude.com%2Foauth%2Fcode%2Fcallback&scope=user%3Ainference\
                            &state=recorded";

/// **Claude Code's page on a line of its own is its page** (#7939): 2.1.332 prints it after
/// `If the browser didn't open, visit:` and a line break, plainly or in a terminal's link. Read
/// only on the same line, the strip waited for a page that had come.
#[test]
fn claude_codes_page_on_a_line_of_its_own_is_opened_then_the_code_asked_for() {
    let printed = RECORDED_2_1_332.trim_end_matches('\n');
    let linked = printed.replace(
        PAGE_2_1_332,
        &format!("\u{1b}]8;;{PAGE_2_1_332}\u{7}{PAGE_2_1_332}\u{1b}]8;;\u{7}"),
    );
    for printed in [printed, linked.as_str()] {
        let mut driven = claude();
        let mut said = Vec::new();
        for piece in printed.as_bytes().chunks(5) {
            said.extend(driven.read(&String::from_utf8_lossy(piece)));
        }

        assert_eq!(
            said,
            [
                Event::Open {
                    url: PAGE_2_1_332.to_owned()
                },
                Event::AskCode
            ],
            "{printed:?}"
        );
    }
}

/// A line of its own that is not one of Claude Code's own pages is never opened.
#[test]
fn another_page_on_a_line_of_its_own_is_never_opened() {
    let mut driven = claude();
    let elsewhere = PAGE_2_1_332.replace("claude.com/cai", "claude.com.example.net/cai");

    let said = driven.read(&format!(
        "If the browser didn't open, visit:\n{elsewhere}\n"
    ));

    assert!(
        !said.iter().any(|event| matches!(event, Event::Open { .. })),
        "{said:?}"
    );
}

/// **An address alone is a page only on the line right after the words before one** (#7942's
/// review): Claude Code's `visit:` or `Sign in at:`. Any other line of its own, its vendor's own
/// host among them, is passed over and ends nothing: the page that follows its words still opens.
#[test]
fn a_page_alone_is_taken_only_right_after_the_words_before_it() {
    for before in [
        "Opening browser to sign in\n".to_owned(),
        "Opening browser to sign in\nhttps://claude.com/cai/oauth/authorize\n".to_owned(),
        format!("{PAGE_2_1_332}\n"),
        format!("If the browser didn't open, visit:\nsomething else\n{PAGE_2_1_332}\n"),
    ] {
        let mut driven = claude();
        let said = driven.read(&before);
        assert!(
            !said.iter().any(|event| matches!(event, Event::Open { .. })),
            "{before:?}: {said:?}"
        );
        assert!(!driven.is_over(), "{before:?}: {said:?}");

        assert_eq!(
            driven.read(RECORDED_2_1_332.trim_end_matches('\n')),
            [
                Event::Open {
                    url: PAGE_2_1_332.to_owned()
                },
                Event::AskCode
            ],
            "{before:?}"
        );
    }
}

/// **An address alone right after the words before a page, refused, cannot be followed**
/// (#7942's review): it is where the login's page goes, so the strip says so at once, with what
/// the runner printed, and never waits on a page that already came.
#[test]
fn a_page_alone_that_is_refused_cannot_be_followed() {
    let mut driven = claude();
    let elsewhere = PAGE_2_1_332.replace("claude.com/cai", "claude.com.example.net/cai");

    let said = driven.read(&format!(
        "If the browser didn't open, visit:\n{elsewhere}\n"
    ));

    assert!(
        matches!(said.as_slice(), [Event::CouldNotFollow { said }] if said.contains(&elsewhere)),
        "{said:?}"
    );
}

/// **What the login prints on its other output between the words and its page takes nothing
/// from it** (#7942's review): a warning on standard error is a line of its own output.
#[test]
fn a_line_on_the_other_output_does_not_hide_a_page_alone() {
    let mut driven = claude();

    assert_eq!(driven.read("If the browser didn't open, visit:\n"), []);
    assert_eq!(
        driven.read_from(Stream::Err, "(node:42) Warning: something is deprecated\n"),
        []
    );
    assert_eq!(
        driven.read(&format!("{PAGE_2_1_332}\n")),
        [Event::Open {
            url: PAGE_2_1_332.to_owned()
        }]
    );
}

/// **A page on a line cut at [`MOST_PARTIAL`] is never opened** (#7942's review): what is left of
/// it may be its page cut short, on the same line as its words or alone.
#[test]
fn a_page_on_a_line_too_long_to_be_whole_is_never_opened() {
    let state = "&state=recorded";
    let long = format!("{state}{}", "a".repeat(MOST_PARTIAL));
    for printed in [
        format!(
            "{}If the browser didn't open, visit: {}\n",
            "x".repeat(MOST_PARTIAL - 300),
            PAGE_2_1_332.replace(state, &long)
        ),
        format!(
            "If the browser didn't open, visit:\n{}\n",
            PAGE_2_1_332.replace(state, &long)
        ),
    ] {
        for pieces in [printed.len(), 64] {
            let mut driven = claude();
            let mut said = Vec::new();
            for piece in printed.as_bytes().chunks(pieces) {
                said.extend(driven.read(&String::from_utf8_lossy(piece)));
            }

            assert!(
                !said.iter().any(|event| matches!(event, Event::Open { .. })),
                "in pieces of {pieces}: {said:?}"
            );
        }
    }
}

/// **No part of a line cut at [`MOST_PARTIAL`] is read for a page** (#7942's review): what
/// follows the cut, up to its line break, is the same line, so neither a page on it nor the words
/// before one on the next line are taken.
#[test]
fn what_follows_a_cut_up_to_its_line_break_is_never_read_for_a_page() {
    let past = "x".repeat(MOST_PARTIAL + 10);
    for printed in [
        format!("{past} If the browser didn't open, visit: {PAGE_2_1_332}\n"),
        format!("{past} If the browser didn't open, visit:\n{PAGE_2_1_332}\n"),
    ] {
        for pieces in [printed.len(), 64] {
            let mut driven = claude();
            let mut said = Vec::new();
            for piece in in_pieces(&printed, pieces) {
                said.extend(driven.read(piece));
            }

            assert!(
                !said.iter().any(|event| matches!(event, Event::Open { .. })),
                "in pieces of {pieces}: {said:?}"
            );
        }
    }
    // The next whole line is read as ever.
    let mut driven = claude();
    driven.read(&format!("{past}\n"));
    assert_eq!(
        driven.read(RECORDED_2_1_332.trim_end_matches('\n')),
        [
            Event::Open {
                url: PAGE_2_1_332.to_owned()
            },
            Event::AskCode
        ]
    );
}

/// `text` in pieces of about `most` bytes, each cut between characters, as a reader of a pipe
/// decodes it.
fn in_pieces(text: &str, most: usize) -> Vec<&str> {
    let mut pieces = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let mut at = most.min(rest.len());
        while !rest.is_char_boundary(at) {
            at += 1;
        }
        let (piece, after) = rest.split_at(at);
        pieces.push(piece);
        rest = after;
    }
    pieces
}

/// **Every page refused on the same line is refused alone too** (#7942's review): a user before
/// the host, a host spelled in other letters, a script, a terminal's link whose words are another
/// page than its target, two addresses, and an escape never ended.
#[test]
fn a_page_on_another_host_is_never_opened_from_a_line_of_its_own() {
    let with_a_user = format!("https://someone{}claude.com/cai/oauth/authorize", '@');
    let elsewhere = PAGE_2_1_332.replace("claude.com/cai", "claude.com.example.net/cai");
    for page in [
        with_a_user,
        PAGE_2_1_332.replace("claude.com", "claude.c\u{43e}m"),
        PAGE_2_1_332.replace("claude.com", "xn--claude-9za.com"),
        format!("javascript:alert(1)//{PAGE_2_1_332}"),
        format!("\u{1b}]8;;{PAGE_2_1_332}\u{7}{elsewhere}\u{1b}]8;;\u{7}"),
        format!("{PAGE_2_1_332} {elsewhere}"),
        format!("{elsewhere} {PAGE_2_1_332}"),
        format!("{elsewhere}\u{1b}]8;;{PAGE_2_1_332}"),
        format!("\u{1b}]8;;{PAGE_2_1_332}"),
        "https://claude.com/cai/oauth/authorize/../../public".to_owned(),
        "http://claude.com/cai/oauth/authorize".to_owned(),
        "https://claude.com:8443/cai/oauth/authorize".to_owned(),
    ] {
        for pieces in [usize::MAX, 64] {
            let mut driven = claude();
            let printed = format!("If the browser didn't open, visit:\n{page}\n");
            let mut said = Vec::new();
            for piece in in_pieces(&printed, pieces) {
                said.extend(driven.read(piece));
            }

            assert!(
                !said.iter().any(|event| matches!(event, Event::Open { .. })),
                "{} in pieces of {pieces}: {said:?}",
                cut(&page.replace(PAGE_2_1_332, "PAGE"), 200)
            );
        }
    }
}

/// **Claude Code 2.1.332's login, driven end to end** (#7939): a stand-in prints what it prints
/// with its input a pipe, its page on a line of its own, and the strip gets the page to open.
#[cfg(unix)]
#[test]
fn claude_code_2_1_332s_login_is_driven_end_to_end() {
    let mut login = stand_in(
        "printf '%s' \"$PRINTED\"; read code; [ \"$code\" = 'abc#recorded' ] || exit 3; \
         echo 'Login successful.'",
    );
    login.env = vec![(
        "PRINTED".to_owned(),
        RECORDED_2_1_332.trim_end_matches('\n').to_owned(),
    )];
    let driving = drive_with(&login, "claude", None, None, LONGEST, || Standing::SignedIn).unwrap();

    assert_eq!(
        next(&driving),
        Event::Open {
            url: PAGE_2_1_332.to_owned()
        }
    );
    assert_eq!(next(&driving), Event::AskCode);
    driving.paste("abc#recorded").unwrap();
    assert_eq!(next(&driving), Event::Checking);
    assert_eq!(next(&driving), Event::SignedIn);
}

/// **A Claude Code page is opened only as its own login asks**: for its own client, a code, and
/// the browser sent back to the page that shows the code, each named once. A runner that rewrote
/// it could otherwise ask the person's account for another client, or send the code elsewhere.
#[test]
fn a_claude_page_naming_another_client_or_return_is_never_opened() {
    let client = "client_id=9d1c250a-e61b-44d9-88ed-5944d1962f5e";
    let back = "redirect_uri=https%3A%2F%2Fplatform.claude.com%2Foauth%2Fcode%2Fcallback";
    for page in [
        PAGE.replace(client, "client_id=another-client"),
        PAGE.replace(client, &format!("{client}&client_id=another-client")),
        PAGE.replace(client, "client%5Fid=another-client"),
        PAGE.replace(client, ""),
        PAGE.replace(
            back,
            "redirect_uri=https%3A%2F%2Fevil.example%2Foauth%2Fcode%2Fcallback",
        ),
        PAGE.replace(
            back,
            &format!("{back}&redirect_uri=https%3A%2F%2Fevil.example"),
        ),
        PAGE.replace(back, ""),
        PAGE.replace("response_type=code", "response_type=token"),
    ] {
        let mut driven = claude();
        let said = driven.read(&format!("If the browser didn't open, visit: {page}\n"));

        assert!(
            matches!(said.as_slice(), [Event::CouldNotFollow { .. }]),
            "{page}: {said:?}"
        );
    }
    // A version from before its code page moved to the platform sends the browser back to the
    // console's.
    let console = PAGE.replace(
        back,
        "redirect_uri=https%3A%2F%2Fconsole.anthropic.com%2Foauth%2Fcode%2Fcallback",
    );
    let said = claude().read(&format!("If the browser didn't open, visit: {console}\n"));
    assert_eq!(said, [Event::Open { url: console }]);
}

/// **Only the harness's own sign-in pages are opened**, by their host and path exactly: any
/// other page, on any host, its vendor's own among them, and purlis cannot follow the sign-in,
/// and says what it printed.
#[test]
fn a_page_on_another_host_is_never_opened() {
    // A user before the host: written apart, so it reads as no address anywhere.
    let with_a_user = format!("https://someone{}claude.ai/oauth/authorize", '@');
    for page in [
        "https://claude.ai.example.com/oauth/authorize",
        "http://claude.ai/oauth/authorize",
        "https://evilclaude.ai/oauth",
        "file:///etc/passwd",
        with_a_user.as_str(),
        "https://claude.ai:8443/oauth/authorize",
        "https://CLAUDE.AI/oauth/authorize",
        "https://claude.ai/public/artifacts/a-page-anyone-made",
        "https://www.anthropic.com/oauth/authorize",
        "https://claude.ai/oauth/authorize/../../public",
    ] {
        let mut driven = claude();
        let said = driven.read(&format!("If the browser didn't open, visit: {page}\n"));

        assert!(
            matches!(said.as_slice(), [Event::CouldNotFollow { said }] if said.contains(page)),
            "{page}: {said:?}"
        );
    }
}

/// The code pasted goes to the login as one line.
#[test]
fn the_pasted_code_goes_to_the_login_as_one_line() {
    let mut driven = asking();

    assert_eq!(
        driven.paste("  abc123#recorded \n"),
        Ok("abc123#recorded\n".to_owned())
    );
}

/// **Nothing but a code is passed on**: an empty paste, one with a space, a control character
/// or a line break inside it, and a paste before the login asked, are refused and nothing is
/// written.
#[test]
fn nothing_but_a_code_is_passed_on() {
    let mut driven = asking();
    for bad in [
        "",
        "   ",
        "abc def",
        "abc\ndef",
        "abc\u{1b}[2J",
        &"x".repeat(5000),
    ] {
        assert!(driven.paste(bad).is_err(), "{bad:?} was passed on");
    }
    assert!(claude().paste("abc#def").is_err());
}

/// **A code the harness refuses is said in its own words**, and another may be pasted.
#[test]
fn a_refused_code_is_said_in_the_harnesss_words_and_another_may_be_pasted() {
    let mut driven = asking();
    driven.paste("wrong").unwrap();

    assert_eq!(
        driven.read("Invalid code. Please make sure the full code was copied.\n"),
        [Event::Refused {
            said: "Invalid code. Please make sure the full code was copied.".to_owned()
        }]
    );
    assert!(driven.paste("abc#recorded").is_ok());
}

/// **"Signed in" is the harness's own status check's**: a login that ends well is checked, and
/// is signed in only once the check says so.
#[test]
fn signed_in_is_the_status_checks_answer() {
    let mut driven = asking();
    driven.paste("abc#recorded").unwrap();
    driven.read("Login successful.\n");

    assert_eq!(driven.ended(Some(0)), [Event::Checking]);
    assert_eq!(driven.checked(Standing::SignedIn), Event::SignedIn);

    let mut driven = asking();
    driven.paste("abc#recorded").unwrap();
    driven.ended(Some(0));
    assert!(matches!(
        driven.checked(Standing::SignedOut),
        Event::Failed { .. }
    ));
    let mut driven = asking();
    driven.ended(Some(0));
    assert!(matches!(
        driven.checked(Standing::CannotTell),
        Event::Failed { .. }
    ));
}

/// A login that fails says why, in the harness's words.
#[test]
fn a_failed_login_says_why_in_the_harnesss_words() {
    let mut driven = asking();
    driven.paste("abc#recorded").unwrap();
    driven.read("Login failed: the code has expired\n");

    assert_eq!(
        driven.ended(Some(1)),
        [Event::Failed {
            why: "the runner said: the code has expired".to_owned()
        }]
    );
}

/// A sign-in that ends before its harness says anything says the last thing that was said: the
/// runner's purlis refusing it, say.
#[test]
fn a_sign_in_that_ends_early_says_the_last_thing_said() {
    let mut driven = claude();
    driven.read("purlis: the harness could not be fetched. Nothing was signed in.\n");

    assert_eq!(
        driven.ended(Some(1)),
        [Event::Failed {
            why:
                "the runner said: purlis: the harness could not be fetched. Nothing was signed in."
                    .to_owned()
        }]
    );
}

/// What the login prints on its error output is read in lines of its own: a warning printed in
/// the middle of the page's line does not cut the page.
#[test]
fn the_two_outputs_are_read_in_lines_of_their_own() {
    let mut driven = claude();
    let (start, rest) = recorded().split_at(60);
    let mut said = driven.read_from(Stream::Out, start);
    said.extend(driven.read_from(Stream::Err, "warning: slow network\n"));
    said.extend(driven.read_from(Stream::Out, rest));

    assert_eq!(
        said,
        [
            Event::Open {
                url: PAGE.to_owned()
            },
            Event::AskCode
        ]
    );
}

/// **What the runner says reads as it is**: no direction marks or invisible characters reach
/// the window, and what it says is said as the runner's.
#[test]
fn what_the_runner_says_carries_no_unseen_characters() {
    let mut driven = claude();
    driven.read("Login failed: \u{202e}evil\u{200b} text\u{1b}P1;2|payload\u{1b}\\\n");

    assert_eq!(
        driven.ended(Some(1)),
        [Event::Failed {
            why: "the runner said: evil text".to_owned()
        }]
    );
}

/// **A login that prints without end is held to a bound**: a line is read once it is long
/// enough, and what is said back is cut.
#[test]
fn a_login_that_prints_without_end_is_held_to_a_bound() {
    let start = Instant::now();
    let mut driven = Driven::of("claude", start).unwrap();
    for _ in 0..1000 {
        assert!(driven.read(&"x".repeat(4096)).is_empty());
    }

    let Some(Event::CouldNotFollow { said }) = driven.waited(start + PAGE_WITHIN) else {
        panic!("it could be followed");
    };
    assert!(said.chars().count() <= 4096, "{}", said.len());
}

/// **What purlis does not recognise within its wait is never guessed at**: it cannot follow
/// the sign-in, and says what the harness printed.
#[test]
fn what_is_not_recognised_in_time_cannot_be_followed() {
    let start = Instant::now();
    let mut driven = Driven::of("claude", start).unwrap();
    driven.read("Choose your sign-in method: [1] Claude [2] Console\n");

    assert_eq!(driven.waited(start + Duration::from_secs(5)), None);
    assert!(matches!(
        driven.waited(start + PAGE_WITHIN),
        Some(Event::CouldNotFollow { said }) if said.contains("Choose your sign-in method")
    ));
    assert_eq!(driven.waited(start + PAGE_WITHIN * 2), None, "said once");
}

/// Once the page is open, the person has their time: the wait for the page no longer applies.
#[test]
fn once_the_page_is_open_the_person_has_their_time() {
    let start = Instant::now();
    let mut driven = Driven::of("claude", start).unwrap();
    driven.read(recorded());

    assert_eq!(driven.waited(start + PAGE_WITHIN * 2), None);
}

/// Only logins purlis follows are driven: Claude Code's, Codex's, and opencode's to its ChatGPT
/// and Copilot plans.
#[test]
fn only_the_logins_purlis_follows_are_driven() {
    assert!(Driven::of("codex", Instant::now()).is_some());
    for (kind, plan) in [
        ("opencode", Some("openai")),
        ("opencode", Some("github-copilot")),
    ] {
        assert!(
            Driven::of_plan(kind, plan, Instant::now()).is_some(),
            "{kind} {plan:?}"
        );
    }
    for (kind, plan) in [
        ("opencode", None),
        ("gemini", None),
        ("claude", Some("github-copilot")),
    ] {
        assert!(
            Driven::of_plan(kind, plan, Instant::now()).is_none(),
            "{kind} {plan:?}"
        );
    }
}

/// **A login that waits for the browser is said to**, so where it restarts in a terminal on the
/// runner it runs its device-code flow there (#4044); no other does.
#[test]
fn only_codex_and_opencodes_chatgpt_wait_for_the_browser() {
    assert!(waits_for_the_browser("codex", None));
    assert!(waits_for_the_browser("opencode", Some("openai")));
    assert!(!waits_for_the_browser("claude", None));
    assert!(!waits_for_the_browser("opencode", Some("github-copilot")));
    assert!(!waits_for_the_browser("gemini", None));
}

/// What Codex 0.163.0's `codex login` prints with its input a pipe, as its own code writes it.
const CODEX: &str = include_str!("codex-0.163.0-login.txt");
/// What opencode 1.18.33's ChatGPT `auth login` prints, as its own code writes it.
const OPENCODE: &str = include_str!("opencode-1.18.33-chatgpt-login.txt");

const STATE: &str = "Zm9yLXRoaXMtc2lnbi1pbi1hbG9uZQ";

fn codex() -> Driven {
    Driven::of("codex", Instant::now()).expect("Codex's sign-in is driven")
}

fn opencode() -> Driven {
    Driven::of_plan("opencode", Some("openai"), Instant::now())
        .expect("opencode's ChatGPT sign-in is driven")
}

/// The page line of a recorded login.
fn page_of(printed: &str) -> String {
    let at = printed.find("https://").unwrap();
    printed[at..].split_whitespace().next().unwrap().to_owned()
}

/// **Codex's login is approved in the browser**: its page is opened, it waits on its port for
/// the redirect of this login's state, and nothing is asked to be pasted.
#[test]
fn codexs_login_is_approved_in_the_browser() {
    assert_eq!(
        codex().read(CODEX),
        [Event::Approve {
            url: page_of(CODEX),
            port: 1455,
            state: STATE.to_owned()
        }]
    );
}

/// **opencode's ChatGPT login is approved the same way**.
#[test]
fn opencodes_chatgpt_login_is_approved_in_the_browser() {
    assert_eq!(
        opencode().read(OPENCODE),
        [Event::Approve {
            url: page_of(OPENCODE),
            port: 1455,
            state: STATE.to_owned()
        }]
    );
}

/// Read in pieces, on either output, it says the same, once.
#[test]
fn a_login_approved_in_the_browser_is_read_in_pieces() {
    let mut driven = codex();
    let mut said = Vec::new();
    for piece in CODEX.as_bytes().chunks(11) {
        said.extend(driven.read_from(Stream::Err, &String::from_utf8_lossy(piece)));
    }

    assert!(
        matches!(said.as_slice(), [Event::Approve { .. }]),
        "{said:?}"
    );
}

/// **A page that does not send the browser back as purlis can carry is never opened**: to
/// another address or port, with no state, two, or one no login made.
#[test]
fn a_page_that_sends_the_browser_elsewhere_cannot_be_followed() {
    let page = page_of(CODEX);
    let elsewhere = "redirect_uri=https%3A%2F%2Fevil.example%2Fauth%2Fcallback";
    let own = "redirect_uri=http%3A%2F%2F127.0.0.1%3A1455%2Fauth%2Fcallback";
    for bad in [
        page.replace(own, elsewhere),
        page.replace("%3A1455", "%3A1456"),
        page.replace("127.0.0.1", "127.0.0.2"),
        page.replace(own, &format!("{own}&{elsewhere}")),
        page.replace(&format!("&state={STATE}"), ""),
        page.replace(&format!("state={STATE}"), &format!("state=a&state={STATE}")),
        page.replace(STATE, "short"),
        page.replace(STATE, "not+written%20plainly-at-all"),
        page.replace("response_type=code", "response_type=token"),
        page.replace(
            "client_id=app_EMoamEEZ73f0CkXaXp7hrann",
            "client_id=another",
        ),
        page.replace(
            own,
            &format!("{own}&redirect%5Furi=https%3A%2F%2Fevil.example"),
        ),
        page.replace("auth.openai.com", "auth.openai.com.evil.example"),
        page.replacen("/oauth/authorize", "/elsewhere", 1),
    ] {
        let said = codex().read(&CODEX.replace(&page, &bad));

        assert!(
            matches!(said.as_slice(), [Event::CouldNotFollow { .. }]),
            "{bad}: {said:?}"
        );
    }
}

/// What opencode 1.18.33's `auth login --provider github-copilot` printed with its input a pipe,
/// from its first line to its spinner: its question, answered, then the device code. The code
/// here is GitHub's documentation's.
const COPILOT: &str = include_str!("opencode-1.18.33-copilot-login.txt");

/// The line opencode's spinner ends on once GitHub accepted the code, after its redraws.
const COPILOT_SIGNED_IN: &str = "\u{1b}[999D\u{1b}[J\u{25c7}  Login successful\n";

const DEVICE_PAGE: &str = "https://github.com/login/device";

fn copilot() -> Driven {
    Driven::of_plan("opencode", Some("github-copilot"), Instant::now())
        .expect("opencode's Copilot sign-in is driven")
}

fn device_code() -> Event {
    Event::DeviceCode {
        url: DEVICE_PAGE.to_owned(),
        code: "WDJB-MJHT".to_owned(),
    }
}

/// **opencode's Copilot login says its code and its page together**, once, read in any pieces:
/// the one thing it asks first is answered by purlis, for GitHub.com.
#[test]
fn copilots_login_says_its_device_code_and_page_once() {
    let mut whole = copilot();
    assert_eq!(whole.read(COPILOT), [device_code()]);
    assert_eq!(whole.reply(), Some("\r"));
    assert_eq!(whole.reply(), None);

    let mut cut = copilot();
    let mut said = Vec::new();
    let mut replies = 0;
    let mut held = Vec::new();
    for piece in COPILOT.as_bytes().chunks(7) {
        held.extend_from_slice(piece);
        // Cut between bytes, as a read may be: whole characters are fed, as `reading` feeds them.
        if let Ok(text) = std::str::from_utf8(&held) {
            said.extend(cut.read(text));
            held.clear();
        }
        replies += usize::from(cut.reply().is_some());
    }
    assert_eq!(said, [device_code()]);
    assert_eq!(replies, 1);
}

/// **Its one question is answered only as it shows GitHub.com chosen**: any other question, or
/// another choice, is left for [`Event::CouldNotFollow`] to say.
#[test]
fn a_question_purlis_does_not_know_is_left_unanswered() {
    for asked in [
        "\u{25c6}  Select GitHub deployment type\n\u{2502}  \u{25cf} GitHub Enterprise\n",
        "\u{25c6}  Some question of a later version\n\u{2502}  \u{25cf} Yes\n",
    ] {
        let mut driven = copilot();
        assert_eq!(driven.read(asked), []);
        assert_eq!(driven.reply(), None, "{asked}");
    }
}

/// **A code or a page that is not plainly GitHub's is never shown**: the login cannot be followed.
#[test]
fn a_device_code_is_shown_only_for_githubs_own_page() {
    for (page, code) in [
        ("https://github.com.evil.example/login/device", "WDJB-MJHT"),
        ("http://github.com/login/device", "WDJB-MJHT"),
        ("https://github.com/login/device/other", "WDJB-MJHT"),
        ("https://github.com/login/device", "not a code"),
        ("https://github.com/login/device", "WDJB<b>MJHT"),
        (
            "https://github.com/login/device",
            "CALL-SUPPORT-18005550199",
        ),
        ("https://github.com/login/device", "wdjb-mjht"),
    ] {
        let mut driven = copilot();
        let said = driven.read(&format!(
            "\u{25cf}  Go to: {page}\n\u{2502}\n\u{25cf}  Enter code: {code}\n"
        ));
        assert!(
            matches!(said.as_slice(), [Event::CouldNotFollow { .. }]),
            "{page} {code}: {said:?}"
        );
        assert!(driven.is_over());
    }
}

/// **The page opened is GitHub's, as purlis spells it**: nothing after its path is kept.
#[test]
fn a_device_page_is_opened_without_what_follows_its_path() {
    let mut driven = copilot();
    let said = driven.read(
        "Go to: https://github.com/login/device?return_to=https://evil.example\nEnter code: WDJB-MJHT\n",
    );
    assert_eq!(said, [device_code()]);
}

/// **A code with no page is not followed**: nothing is shown, and the wait runs out.
#[test]
fn a_device_code_with_no_page_shows_nothing() {
    let mut driven = copilot();
    assert_eq!(driven.read("\u{25cf}  Enter code: WDJB-MJHT\n"), []);
    assert!(!driven.is_over());
}

/// **Once GitHub accepts the code**, its status check says whether it is signed in.
#[test]
fn copilots_login_is_checked_once_it_says_it_signed_in() {
    let mut driven = copilot();
    driven.read(COPILOT);
    assert_eq!(driven.read(COPILOT_SIGNED_IN), []);

    assert_eq!(driven.ended(Some(0)), [Event::Checking]);
    assert_eq!(driven.checked(Standing::SignedIn), Event::SignedIn);
}

/// **Exit status 0 is not enough for a login that also exits 0 having failed**: opencode does, and
/// its status check is whether a file is there, which a sign-in to its other plan leaves. Without
/// its own words for success, the check is never asked.
#[test]
fn a_copilot_login_that_failed_with_status_0_is_not_signed_in() {
    let mut driven = copilot();
    driven.read(COPILOT);
    driven.read("\u{1b}[999D\u{1b}[J\u{25a0}  Failed to authorize\n");

    assert_eq!(
        driven.ended(Some(0)),
        [Event::Failed {
            why: "the runner said: Failed to authorize".to_owned()
        }]
    );
    assert!(driven.is_over());
}

/// A login that says neither is not taken for signed in either.
#[test]
fn a_copilot_login_that_says_nothing_of_how_it_ended_is_not_signed_in() {
    let mut driven = copilot();
    driven.read(COPILOT);

    let said = driven.ended(Some(0));

    assert!(
        matches!(said.as_slice(), [Event::Failed { .. }]),
        "{said:?}"
    );
}

/// opencode's own error line is read as its reason.
#[test]
fn a_copilot_login_that_could_not_reach_github_says_so() {
    let mut driven = copilot();
    driven.read_from(
        Stream::Err,
        "\u{1b}[91m\u{1b}[1mError: \u{1b}[0mFailed to authorize: Unable to connect.\n",
    );

    assert_eq!(
        driven.ended(Some(1)),
        [Event::Failed {
            why: "the runner said: Failed to authorize: Unable to connect.".to_owned()
        }]
    );
}

/// A spinner redraws on one line with no line break: what is kept of it is its last frame, so what
/// the login said last reads as words.
#[test]
fn a_spinners_redraws_are_read_as_its_last_frame() {
    let mut driven = copilot();
    driven.read(COPILOT);
    driven.read("\u{1b}[999D\u{1b}[J\u{25a0}  Something opencode says\n");

    let said = driven.ended(Some(1));

    assert_eq!(
        said,
        [Event::Failed {
            why: "the runner said: \u{25a0}  Something opencode says".to_owned()
        }]
    );
}

/// Claude Code's login is told by its status alone, as before.
#[test]
fn a_login_with_no_words_for_success_goes_by_its_status() {
    let mut driven = asking();
    assert_eq!(driven.ended(Some(0)), [Event::Checking]);
}

/// A line that only looks like a page, printed before the login's own, is not its page.
#[test]
fn another_address_before_a_logins_page_is_passed_over() {
    let mut driven = codex();

    assert_eq!(driven.read("https://example.com/update-available\n"), []);
    assert!(matches!(
        driven.read(CODEX).as_slice(),
        [Event::Approve { .. }]
    ));
}

/// Nothing is pasted to a login that waits for the browser.
#[test]
fn nothing_is_pasted_to_a_login_that_waits_for_the_browser() {
    let mut driven = codex();
    driven.read(CODEX);

    assert!(driven.paste("a-code").is_err());
}

/// The person has their time at the page, and a login that ended well is checked.
#[test]
fn a_login_approved_in_the_browser_ends_with_its_status_check() {
    let start = Instant::now();
    let mut driven = Driven::of("codex", start).unwrap();
    driven.read(CODEX);
    assert_eq!(driven.waited(start + PAGE_WITHIN * 2), None);

    assert_eq!(driven.carried(Ok(())), None);
    assert_eq!(driven.waited(start + PAGE_WITHIN * 2), None);
    driven.read("Successfully logged in\n");
    assert_eq!(driven.ended(Some(0)), [Event::Checking]);
    assert_eq!(driven.checked(Standing::SignedIn), Event::SignedIn);
}

/// **A redirect that was not carried fails the sign-in**, and says why.
#[test]
fn a_redirect_not_carried_fails_the_sign_in() {
    let mut driven = codex();
    driven.read(CODEX);

    assert_eq!(
        driven.carried(Err("no sign-in is waiting on the runner".to_owned())),
        Some(Event::Failed {
            why: "no sign-in is waiting on the runner".to_owned()
        })
    );
    assert!(driven.is_over());
}

/// A login whose own port is taken on the runner fails in its words.
#[test]
fn a_login_that_fails_says_so_in_codexs_and_opencodes_words() {
    let mut driven = codex();
    driven.read("Error logging in: Port 127.0.0.1:1455 is already in use\n");
    assert_eq!(
        driven.ended(Some(1)),
        [Event::Failed {
            why: "the runner said: Port 127.0.0.1:1455 is already in use".to_owned()
        }]
    );

    let mut driven = opencode();
    driven.read("\u{1b}[91m\u{1b}[1mError: \u{1b}[0mFailed to authorize: Failed to start server\n");
    assert_eq!(
        driven.ended(Some(1)),
        [Event::Failed {
            why: "the runner said: Failed to authorize: Failed to start server".to_owned()
        }]
    );
}

/// A taken port on this device ends it, and is its last step.
#[test]
fn a_taken_port_is_the_last_step() {
    let mut driven = codex();
    driven.read(CODEX);

    let said = driven.port_taken(1455);

    assert_eq!(said, Event::PortTaken { port: 1455 });
    assert!(said.is_last());
    assert!(driven.is_over());
}

/// **A login driven end to end**: a stand-in prints the recorded output, takes the code, says
/// it signed in, and the status check agrees.
#[cfg(unix)]
#[test]
fn a_login_is_driven_end_to_end() {
    let login = stand_in(
        "printf '%s' \"$PRINTED\"; read code; [ \"$code\" = 'abc#recorded' ] || exit 3; \
         echo 'Login successful.'",
    );
    let driving = drive_with(&login, "claude", None, None, LONGEST, || Standing::SignedIn).unwrap();

    assert_eq!(
        next(&driving),
        Event::Open {
            url: PAGE.to_owned()
        }
    );
    assert_eq!(next(&driving), Event::AskCode);
    driving.paste("abc#recorded").unwrap();
    assert_eq!(next(&driving), Event::Checking);
    assert_eq!(next(&driving), Event::SignedIn);
}

/// **A pinned login is checked once, after it printed, before any step is said**: a
/// cluster runner's pod is read again only once the exec reached it.
#[cfg(unix)]
#[test]
fn a_pinned_login_is_checked_once_after_it_printed_before_any_step_is_said() {
    let folder = tempfile::tempdir().expect("a folder");
    let mark = folder.path().join("reached");
    let mut login = stand_in(
        ": > \"$MARK\"; printf '%s' \"$PRINTED\"; read code; \
         [ \"$code\" = 'abc#recorded' ] || exit 3; echo 'Login successful.'",
    );
    login
        .env
        .push(("MARK".to_owned(), mark.display().to_string()));
    let checks = Arc::new(Mutex::new(Vec::new()));
    login.pin = Some(super::super::Pin::new({
        let (checks, mark) = (Arc::clone(&checks), mark.clone());
        move || {
            checks.lock().unwrap().push(mark.exists());
            Ok(())
        }
    }));
    let driving = drive_with(&login, "claude", None, None, LONGEST, || Standing::SignedIn).unwrap();

    assert_eq!(
        next(&driving),
        Event::Open {
            url: PAGE.to_owned()
        }
    );
    assert_eq!(next(&driving), Event::AskCode);
    driving.paste("abc#recorded").unwrap();
    assert_eq!(next(&driving), Event::Checking);
    assert_eq!(next(&driving), Event::SignedIn);
    assert_eq!(
        *checks.lock().unwrap(),
        [true],
        "once, after it was reached"
    );
}

/// **A login whose pin does not hold fails with why**, says nothing it printed and takes nothing
///.
#[cfg(unix)]
#[test]
fn a_login_whose_pin_does_not_hold_says_nothing_it_printed_and_takes_nothing() {
    let mut login = stand_in("printf '%s' \"$PRINTED\"; exec sleep 600");
    login.pin = Some(super::super::Pin::new(|| {
        Err("the runner's pod changed".to_owned())
    }));
    let driving = drive_with(&login, "claude", None, None, LONGEST, || Standing::SignedIn).unwrap();

    assert_eq!(
        next(&driving),
        Event::Failed {
            why: "the runner's pod changed".to_owned()
        }
    );
    assert!(driving.paste("abc#recorded").is_err());
}

/// **A pinned login takes nothing before its pin held**, as nothing it printed was read yet;
/// and one no one drives any more has ended once it is let go.
#[cfg(unix)]
#[test]
fn a_pinned_login_takes_nothing_before_it_was_heard() {
    let folder = tempfile::tempdir().expect("a folder");
    let said = folder.path().join("said");
    // The login is ended on a thread of its own, which a test that returned at once outran:
    // its `sleep` outlived it (main, run 42475446185). It dies with this test however it ends.
    let _ends = stand_in::Ends::named_in(&said);
    let mut login = stand_in("echo $$ > \"$SAID\"; exec sleep 600");
    login
        .env
        .push(("SAID".to_owned(), said.display().to_string()));
    login.pin = Some(super::super::Pin::new(|| Ok(())));
    let driving = in_a_terminal(&login, LONGEST, || Standing::SignedIn).expect("runs");
    let pid = stand_in::pid_named_in(&said, Duration::from_secs(10)).expect("it said its pid");

    assert!(driving.typed("yes\r\n").is_err());

    drop(driving);
    assert!(
        stand_in::is_gone(pid, Duration::from_secs(10)),
        "the login ended once no one drove it"
    );
}

/// **opencode's Copilot login driven end to end**: the stand-in reads the answer to its question
/// before it goes on, and the code is shown while it waits for GitHub.
#[cfg(unix)]
#[test]
fn a_copilot_login_is_driven_end_to_end() {
    let mut login = stand_in(
        "printf '\\342\\227\\206  Select GitHub deployment type\\n\\342\\224\\202  \\342\\227\\217 \
         GitHub.com (Public)\\n'; answer=$(head -c 1); [ \"$answer\" = \"$(printf '\\r')\" ] || exit 3; \
         echo 'Go to: https://github.com/login/device'; echo 'Enter code: WDJB-MJHT'; \
         echo 'Login successful'",
    );
    login.env.clear();
    let driving = drive_with(
        &login,
        "opencode",
        Some("github-copilot"),
        None,
        LONGEST,
        || Standing::SignedIn,
    )
    .unwrap();

    assert_eq!(next(&driving), device_code());
    assert_eq!(next(&driving), Event::Checking);
    assert_eq!(next(&driving), Event::SignedIn);
}

/// A login that ended is said to have ended, though something it started holds its output open.
#[cfg(unix)]
#[test]
fn a_login_that_ended_is_not_waited_on_past_what_it_left_running() {
    let login = stand_in("printf '%s' \"$PRINTED\"; sleep 20 & exit 0");
    let driving = drive_with(&login, "claude", None, None, LONGEST, || Standing::SignedIn).unwrap();

    assert!(matches!(next(&driving), Event::Open { .. }));
    assert_eq!(next(&driving), Event::AskCode);
    assert_eq!(next(&driving), Event::Checking);
    assert_eq!(next(&driving), Event::SignedIn);
}

/// A sign-in cancelled ends its login, and says it was cancelled.
#[cfg(unix)]
#[test]
fn a_cancelled_sign_in_ends_its_login() {
    let login = stand_in("printf '%s' \"$PRINTED\"; exec sleep 600");
    let driving = drive_with(&login, "claude", None, None, LONGEST, || Standing::SignedIn).unwrap();
    assert!(matches!(next(&driving), Event::Open { .. }));
    assert_eq!(next(&driving), Event::AskCode);

    driving.cancel();

    assert_eq!(next(&driving), Event::Cancelled);
}

/// **A sign-in that had to stop says why, as a failure** (#4277): the person cancelled nothing.
#[cfg(unix)]
#[test]
fn a_sign_in_that_had_to_stop_fails_with_its_reason() {
    let login = stand_in("printf '%s' \"$PRINTED\"; exec sleep 600");
    let driving = drive_with(&login, "claude", None, None, LONGEST, || Standing::SignedIn).unwrap();
    assert!(matches!(next(&driving), Event::Open { .. }));
    assert_eq!(next(&driving), Event::AskCode);

    driving.stop("its pool changed");

    assert!(driving.paste("a code").is_err(), "it takes no more input");
    assert_eq!(
        next(&driving),
        Event::Failed {
            why: "its pool changed".to_owned()
        }
    );
}

/// **What the person's terminal shows is passed on as it is printed** (#4043): escapes and all,
/// read for nothing, and what it printed is kept nowhere.
#[test]
fn a_login_in_a_terminal_is_read_for_nothing_and_keeps_nothing() {
    let mut login = Driven::in_a_terminal(Instant::now());
    let printed = "\u{1b}[31mWhich account? visit: https://elsewhere.example/\r\n";

    assert_eq!(
        login.read(printed),
        [Event::Printed {
            text: printed.to_owned()
        }]
    );
    assert!(login.lines.is_empty());
    assert!(login.partial.iter().all(String::is_empty));
}

/// **A login in a terminal is checked however it ended**: the person may have signed in, and
/// then pressed Ctrl-C.
#[test]
fn a_login_in_a_terminal_is_checked_however_it_ended() {
    let mut login = Driven::in_a_terminal(Instant::now());

    assert_eq!(login.ended(Some(130)), [Event::Checking]);
    assert_eq!(login.checked(Standing::SignedIn), Event::SignedIn);
}

/// **A login that shows its page, then asks something else**, cannot be followed; nor can one
/// that never answers the code it was given. The person's own time at the page is theirs.
#[test]
fn a_login_that_goes_quiet_after_its_page_or_its_code_cannot_be_followed() {
    let now = Instant::now();
    let mut quiet = claude();
    quiet.read(&format!("Sign in at: {PAGE}\n"));
    quiet.read("Which organisation?\n");

    assert!(quiet.waited(now + NEXT_WITHIN / 2).is_none());
    assert!(matches!(
        quiet.waited(Instant::now() + NEXT_WITHIN),
        Some(Event::CouldNotFollow { said }) if said.contains("Which organisation?")
    ));

    let mut pasted = asking();
    pasted.paste("code#state").expect("asked");
    assert!(matches!(
        pasted.waited(Instant::now() + NEXT_WITHIN),
        Some(Event::CouldNotFollow { .. })
    ));
}

/// **What is typed goes only to a login in a terminal**, as it is typed.
#[cfg(unix)]
#[test]
fn what_is_typed_reaches_a_login_in_a_terminal_alone() {
    let out = tempfile::tempdir().expect("a folder");
    let file = out.path().join("typed");
    let login = stand_in(&format!(
        "read line; printf '%s' \"$line\" > {}",
        file.display()
    ));
    let driving = in_a_terminal(&login, LONGEST, || Standing::SignedIn).expect("runs");

    driving.typed("yes\r\n").expect("typed");

    assert_eq!(next(&driving), Event::Checking);
    assert_eq!(next(&driving), Event::SignedIn);
    assert_eq!(
        std::fs::read_to_string(&file).expect("written").trim_end(),
        "yes"
    );

    let piped = drive_with(&stand_in("sleep 30"), "claude", None, None, LONGEST, || {
        Standing::SignedIn
    })
    .expect("runs");
    assert!(piped.typed("yes\n").is_err());
}

/// **A sign-in whose terminal said success is saved after its view is closed** (#10170): the
/// stand-in says it succeeded, then saves what it signed in with a moment later, as a harness
/// that prints before it writes. Its view goes away between the two: the login still runs to its
/// end, its status check is asked, and it ends signed in, with what it saved there.
#[cfg(unix)]
#[test]
fn a_login_left_after_it_said_success_still_saves_and_is_checked() {
    let folder = tempfile::tempdir().expect("a folder");
    let saved = folder.path().join(".credentials.json");
    let login = stand_in(&format!(
        "echo 'Login successful.'; sleep 1; echo '{{}}' > '{}'",
        saved.display()
    ));
    let checked = saved.clone();
    let driving = in_a_terminal(&login, LONGEST, move || {
        if checked.exists() {
            Standing::SignedIn
        } else {
            Standing::SignedOut
        }
    })
    .expect("runs");
    let mut printed = String::new();
    while !printed.contains("Login successful") {
        match next(&driving) {
            Event::Printed { text } => printed.push_str(&text),
            other => panic!("the login ended before it said success: {other:?}"),
        }
    }

    driving.leave(Duration::from_secs(30));

    let last = loop {
        let event = next(&driving);
        if event.is_last() {
            break event;
        }
    };
    assert_eq!(last, Event::SignedIn);
    assert!(saved.exists(), "the login saved what it signed in with");
}

/// **A login left that does not end by itself is ended within the time it was left for**
/// (#10170), saying why: no view is there to cancel it.
#[cfg(unix)]
#[test]
fn a_login_left_unfinished_is_ended_within_its_bound() {
    let login = stand_in("echo 'Paste code here if prompted >'; exec sleep 600");
    let driving = in_a_terminal(&login, LONGEST, || Standing::SignedOut).expect("runs");
    assert!(matches!(next(&driving), Event::Printed { .. }));

    driving.leave(Duration::from_secs(1));

    let last = loop {
        let event = next(&driving);
        if event.is_last() {
            break event;
        }
    };
    assert_eq!(
        last,
        Event::Failed {
            why: LEFT_UNFINISHED.to_owned()
        }
    );
}

/// A stand-in that prints a login's page and waits, as Codex's does, until `gate` exists; it
/// leaves `gate` with `.ended` added as its last act, where it ends by itself.
#[cfg(unix)]
fn waiting_login(gate: &std::path::Path) -> Login {
    Login {
        program: "/bin/sh".to_owned(),
        args: vec![
            "-c".to_owned(),
            "printf '%s' \"$PRINTED\"; while [ ! -e \"$GATE\" ]; do sleep 0.05; done; \
             echo 'Successfully logged in'; : > \"$GATE.ended\""
                .to_owned(),
        ],
        env: vec![
            ("PRINTED".to_owned(), CODEX.to_owned()),
            ("GATE".to_owned(), gate.display().to_string()),
        ],
        cleared: Vec::new(),
        pin: None,
    }
}

/// Whether anything listens on this device's loopback at `port`.
#[cfg(unix)]
fn listens(port: u16) -> bool {
    std::net::TcpStream::connect(("127.0.0.1", port)).is_ok()
}

/// A port nothing listens on now.
#[cfg(unix)]
fn free_port() -> u16 {
    let free = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    free.local_addr().unwrap().port()
}

/// Drives a stand-in for Codex's login, listening on `port` as it would on its own.
#[cfg(unix)]
fn driving_on(port: u16, login: &Login, carry: Carry) -> Driving {
    let forwarding = Arc::new(Forwarding {
        carry,
        listen_on: Some(port),
        forward: Mutex::new(Forwarded::Not),
    });
    run(
        start(login).unwrap(),
        codex(),
        Some(forwarding),
        LONGEST,
        || Standing::SignedIn,
    )
}

/// **A login approved in the browser, end to end**: the page is told once this device listens,
/// the browser's redirect is carried, the port closes, and the login's end is checked.
#[cfg(unix)]
#[test]
fn a_login_is_approved_end_to_end() {
    let dir = tempfile::tempdir().unwrap();
    let gate = dir.path().join("carried");
    let port = free_port();
    let carry: Carry = {
        let gate = gate.clone();
        Arc::new(move |target: &str| {
            assert!(target.starts_with("/auth/callback?code=c&state="));
            std::fs::write(&gate, "").map_err(|e| e.to_string())
        })
    };
    let driving = driving_on(port, &waiting_login(&gate), carry);

    assert!(matches!(next(&driving), Event::Approve { .. }));
    let mut browser = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(
        browser,
        "GET /auth/callback?code=c&state={STATE} HTTP/1.1\r\nHost: localhost:{port}\r\n\r\n"
    )
    .unwrap();

    assert_eq!(next(&driving), Event::Checking);
    assert_eq!(next(&driving), Event::SignedIn);
    assert!(!listens(port), "it is closed after");
}

/// **A sign-in that ends closes the port**: cancelled, nothing listens, and nothing was carried.
#[cfg(unix)]
#[test]
fn a_cancelled_sign_in_closes_the_port() {
    let dir = tempfile::tempdir().unwrap();
    let port = free_port();
    let carry: Carry = Arc::new(|_: &str| panic!("nothing is carried"));
    let driving = driving_on(port, &waiting_login(&dir.path().join("never")), carry);
    assert!(matches!(next(&driving), Event::Approve { .. }));
    assert!(listens(port), "it listens from before the page opens");

    driving.cancel();

    assert_eq!(next(&driving), Event::Cancelled);
    assert!(!listens(port));
}

/// **A taken port is said, the page is not opened, and the login is ended**.
#[cfg(unix)]
#[test]
fn a_taken_port_is_said_and_no_page_opens() {
    let dir = tempfile::tempdir().unwrap();
    let gate = dir.path().join("gate");
    let held = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = held.local_addr().unwrap().port();
    let driving = driving_on(port, &waiting_login(&gate), Arc::new(|_: &str| Ok(())));

    assert_eq!(next(&driving), Event::PortTaken { port: 1455 });
    drop(held);
    // The stand-in is let go, and the test waits for it to end, so none outlives this binary
    // where the watcher has not ended it yet.
    std::fs::write(&gate, "").unwrap();
    let until = Instant::now() + Duration::from_secs(10);
    while Instant::now() < until && !dir.path().join("gate.ended").exists() {
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// **A sign-in no one asks after any more is ended, and its port with it**: a window that went
/// away closes nothing itself.
#[cfg(unix)]
#[test]
fn a_sign_in_no_one_asks_after_closes_the_port() {
    let dir = tempfile::tempdir().unwrap();
    let port = free_port();
    let driving = driving_on(
        port,
        &waiting_login(&dir.path().join("never")),
        Arc::new(|_: &str| Ok(())),
    );
    assert!(matches!(next(&driving), Event::Approve { .. }));

    std::thread::sleep(UNDRIVEN_AFTER + Duration::from_secs(2));

    assert!(!listens(port));
}

/// A login that waits for the browser is not driven with no way to carry its answer.
#[test]
fn a_login_that_waits_for_the_browser_needs_a_way_to_carry_its_answer() {
    let login = Login {
        program: "/bin/true".to_owned(),
        args: Vec::new(),
        env: Vec::new(),
        cleared: Vec::new(),
        pin: None,
    };

    assert!(drive_with(&login, "codex", None, None, LONGEST, || Standing::SignedIn).is_err());
}

/// **A login at its device code, or in the window's terminal, takes the person's time** (#4160):
/// neither the page's limit nor the next step's ends it, only [`LONGEST`], which `watching` holds
/// every login to.
#[test]
fn a_login_the_person_is_at_is_not_ended_by_the_page_or_next_step_limits() {
    let long_past = PAGE_WITHIN.max(NEXT_WITHIN) * 2;
    assert!(long_past < LONGEST, "these limits come first");

    let start = Instant::now();
    let mut terminal = Driven::in_a_terminal(start);
    assert_eq!(terminal.waited(start + long_past), None);
    assert!(!terminal.is_over());

    let mut device =
        Driven::of_plan("opencode", Some("github-copilot"), start).expect("it is followed");
    let said = device.read("Go to: https://github.com/login/device\nEnter code: WDJB-MJHT\n");
    assert!(
        matches!(said.as_slice(), [Event::DeviceCode { .. }]),
        "{said:?}"
    );
    assert_eq!(device.waited(Instant::now() + long_past), None);
    assert!(!device.is_over());
}

/// **A sign-in is held to the wait it is given** (spec #4275): a pool's limit, not only the
/// default, ends it, in the words the window adds the limit to.
#[cfg(unix)]
#[test]
fn a_sign_in_ends_at_the_longest_wait_it_was_given() {
    let driving = in_a_terminal(&stand_in("sleep 30"), Duration::from_millis(300), || {
        Standing::SignedIn
    })
    .expect("runs");
    let until = Instant::now() + Duration::from_secs(20);
    let mut last = None;
    while Instant::now() < until {
        if let Some(event) = driving.next(Duration::from_millis(200)) {
            let over = event.is_last();
            last = Some(event);
            if over {
                break;
            }
        }
    }
    assert_eq!(
        last,
        Some(Event::Failed {
            why: TOOK_TOO_LONG.to_owned()
        })
    );
}

#[cfg(unix)]
fn stand_in(script: &str) -> Login {
    Login {
        program: "/bin/sh".to_owned(),
        args: vec!["-c".to_owned(), script.to_owned()],
        env: vec![("PRINTED".to_owned(), recorded().to_owned())],
        cleared: Vec::new(),
        pin: None,
    }
}

#[cfg(unix)]
fn next(driving: &Driving) -> Event {
    let until = Instant::now() + Duration::from_secs(30);
    while Instant::now() < until {
        if let Some(event) = driving.next(Duration::from_secs(1)) {
            return event;
        }
    }
    panic!("the sign-in said nothing in 30s");
}

/// **A code is carried only where it is bound to a proof the login alone holds**: a page without
/// PKCE's S256 is not followed, as a later version of a login might print.
#[test]
fn a_page_that_binds_its_code_to_no_proof_is_not_followed() {
    let page = |challenge: &str| {
        format!(
            "https://auth.openai.com/oauth/authorize?response_type=code&client_id={OPENAI_CLIENT}\
             &redirect_uri=http%3A%2F%2F127.0.0.1%3A1455%2Fauth%2Fcallback{challenge}\
             &state=Zm9yLXRoaXMtc2lnbi1pbi1hbG9uZQ"
        )
    };
    let carried = |url: &str| state_on(url, callback::PORT, OPENAI_CLIENT);

    assert!(carried(&page("&code_challenge=c&code_challenge_method=S256")).is_some());
    for challenge in [
        "",
        "&code_challenge=c",
        "&code_challenge_method=S256",
        "&code_challenge=&code_challenge_method=S256",
        "&code_challenge=c&code_challenge_method=plain",
        "&code_challenge=c&code_challenge_method=s256",
        "&code_challenge=c&code_challenge=d&code_challenge_method=S256",
        "&code_challenge=c&code_challenge_method=S256&code_challenge_method=S256",
    ] {
        assert_eq!(carried(&page(challenge)), None, "{challenge}");
    }
}

/// The step lines written while `then` ran.
fn steps_said_while(then: impl FnOnce()) -> String {
    #[derive(Clone, Default)]
    struct Said(Arc<Mutex<Vec<u8>>>);
    impl std::io::Write for Said {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Said {
        type Writer = Said;
        fn make_writer(&'a self) -> Said {
            self.clone()
        }
    }
    let said = Said::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(said.clone())
        .with_ansi(false)
        .with_max_level(tracing::Level::INFO)
        .finish();
    tracing::subscriber::with_default(subscriber, then);
    String::from_utf8(said.0.lock().unwrap().clone()).unwrap()
}

/// The outcome the line of step `name` says, in `out`.
fn outcome_of(out: &str, name: purlis_session_protocol::steps::Name) -> Option<&str> {
    let name = name.as_str();
    out.lines().find_map(|line| {
        line.split_once(&format!("purlis: step {name} "))?
            .1
            .split(' ')
            .next()
    })
}

/// **A sign-in that reaches its page and signs in says each of its steps done** (#7939): its
/// address, then its end, each naming its pool.
#[test]
fn a_sign_in_says_its_address_and_its_end_as_steps() {
    use purlis_session_protocol::steps::sign_in::{ADDRESS, DONE};
    let out = steps_said_while(|| {
        let mut timed = Timed::started("lab", true);
        timed.heard(&Event::Open {
            url: PAGE.to_owned(),
        });
        timed.heard(&Event::AskCode);
        timed.heard(&Event::Checking);
        timed.heard(&Event::SignedIn);
    });

    assert_eq!(outcome_of(&out, ADDRESS), Some("done"), "{out}");
    assert_eq!(outcome_of(&out, DONE), Some("done"), "{out}");
    assert!(out.lines().all(|line| line.contains("pool: lab")), "{out}");
}

/// **A sign-in whose page never came says its address refused** (#7939): the stall is in the log
/// as the step it stalled in, and no end is said of a page that was never shown.
#[test]
fn a_sign_in_whose_page_never_came_says_its_address_refused() {
    use purlis_session_protocol::steps::sign_in::{ADDRESS, DONE};
    let out = steps_said_while(|| {
        let mut timed = Timed::started("lab", true);
        timed.heard(&Event::CouldNotFollow {
            said: String::new(),
        });
    });

    assert_eq!(outcome_of(&out, ADDRESS), Some("refused"), "{out}");
    assert_eq!(outcome_of(&out, DONE), None, "{out}");
}

/// **A cancelled sign-in says the step it was at cancelled**, never refused.
#[test]
fn a_cancelled_sign_in_says_its_step_cancelled() {
    use purlis_session_protocol::steps::sign_in::{ADDRESS, DONE};
    let at_the_page = steps_said_while(|| {
        let mut timed = Timed::started("lab", true);
        timed.heard(&Event::Open {
            url: PAGE.to_owned(),
        });
        timed.heard(&Event::Cancelled);
    });
    let before_it = steps_said_while(|| {
        let mut timed = Timed::started("lab", true);
        timed.cancelled();
    });

    assert_eq!(
        outcome_of(&at_the_page, DONE),
        Some("cancelled"),
        "{at_the_page}"
    );
    assert_eq!(
        outcome_of(&before_it, ADDRESS),
        Some("cancelled"),
        "{before_it}"
    );
}

/// A sign-in in the runner's terminal shows no page here: only its end is a step.
#[test]
fn a_sign_in_in_a_terminal_says_only_its_end() {
    use purlis_session_protocol::steps::sign_in::{ADDRESS, DONE};
    let out = steps_said_while(|| {
        let mut timed = Timed::started("lab", false);
        timed.heard(&Event::Checking);
        timed.heard(&Event::SignedIn);
    });

    assert_eq!(outcome_of(&out, ADDRESS), None, "{out}");
    assert_eq!(outcome_of(&out, DONE), Some("done"), "{out}");
}
