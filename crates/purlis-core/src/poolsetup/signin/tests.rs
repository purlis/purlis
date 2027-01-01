// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

fn signs_in() -> SignsIn {
    SignsIn {
        kubeconfig: "/home/ada/.kube/config".into(),
        context: "kind-team".into(),
        program: "/opt/homebrew/bin/made-up-plugin".into(),
        wanted: Wanted {
            command: "made-up-plugin".into(),
            args: ["get-token", "--token", "HIDDEN-1", "--password=HIDDEN-2"]
                .map(str::to_owned)
                .to_vec(),
            env: vec![
                ("PATH".into(), "/opt/tools".into()),
                ("SOME_SECRET".into(), "HIDDEN-3".into()),
            ],
            server: Some("https://10.0.0.1:6443".into()),
            proxy: Some("http://ada:HIDDEN-4@proxy.example:3128".into()),
            certificate_file: Some("/etc/ca.pem".into()),
            certificate: Some("b5d4045c".into()),
            certificate_name: None,
            unchecked: false,
            acts_as: vec![("as".into(), "grace".into())],
            interactive_mode: Some("Never".into()),
            cluster_details: Some(serde_json::json!({"audience": "team"})),
        },
    }
}

fn question_of(config: &Path, signs_in: &SignsIn) -> Question {
    asked(config, signs_in).unwrap().expect("it is asked about")
}

fn say_yes(config: &Path, signs_in: &SignsIn) {
    let id = question_of(config, signs_in).id;
    confirm(config, signs_in, Yes::Shown(&id)).unwrap();
}

#[test]
fn a_program_is_asked_about_until_the_person_says_yes_to_it() {
    let config = tempfile::tempdir().unwrap();
    let signs_in = signs_in();
    assert!(!confirmed(config.path(), &signs_in));
    let question = question_of(config.path(), &signs_in);
    assert_eq!(question.program, "/opt/homebrew/bin/made-up-plugin");
    assert_eq!(question.changed, []);
    confirm(config.path(), &signs_in, Yes::Shown(&question.id)).unwrap();
    assert!(confirmed(config.path(), &signs_in));
    assert_eq!(asked(config.path(), &signs_in).unwrap(), None);
}

type Change = fn(&mut SignsIn);

#[test]
fn each_part_that_changes_is_asked_about_again_and_named() {
    let changes: [(Part, Change); 14] = [
        (Part::Kubeconfig, |one| one.kubeconfig = "/tmp/other".into()),
        (Part::Context, |one| one.context = "renamed".into()),
        (Part::Program, |one| one.program = "/usr/local/bin/p".into()),
        (Part::Arguments, |one| one.wanted.args.push("--more".into())),
        (Part::Variables, |one| {
            one.wanted.env[1].1 = "another".into();
        }),
        (Part::Server, |one| {
            one.wanted.server = Some("https://10.0.0.2".into());
        }),
        (Part::Proxy, |one| one.wanted.proxy = None),
        (Part::CertificateFile, |one| {
            one.wanted.certificate_file = None;
        }),
        (Part::Certificate, |one| {
            one.wanted.certificate = Some("another".into());
        }),
        (Part::ActsAs, |one| {
            one.wanted
                .acts_as
                .push(("as-groups".into(), "admins".into()));
        }),
        (Part::InteractiveMode, |one| {
            one.wanted.interactive_mode = None;
        }),
        (Part::ClusterDetails, |one| {
            one.wanted.cluster_details = Some(serde_json::json!({"audience": "another"}));
        }),
        (Part::CertificateCheck, |one| one.wanted.unchecked = true),
        (Part::CertificateName, |one| {
            one.wanted.certificate_name = Some("other".into());
        }),
    ];
    for (part, change) in changes {
        let config = tempfile::tempdir().unwrap();
        say_yes(config.path(), &signs_in());
        let mut now = signs_in();
        change(&mut now);
        assert!(!confirmed(config.path(), &now), "{part:?}");
        assert_eq!(question_of(config.path(), &now).changed, [part]);
    }
}

#[test]
fn a_context_with_nothing_in_common_is_asked_about_as_a_first_one() {
    let config = tempfile::tempdir().unwrap();
    say_yes(config.path(), &signs_in());
    let mut other = signs_in();
    other.context = "another".into();
    other.wanted.server = Some("https://10.9.9.9".into());
    assert_eq!(question_of(config.path(), &other).changed, []);
}

#[test]
fn moving_text_between_two_arguments_is_a_change() {
    let config = tempfile::tempdir().unwrap();
    let mut one = signs_in();
    one.wanted.args = vec!["ab".into(), "c".into()];
    say_yes(config.path(), &one);
    one.wanted.args = vec!["a".into(), "bc".into()];
    assert!(!confirmed(config.path(), &one));
}

#[test]
fn a_yes_to_what_was_shown_before_a_change_is_refused() {
    let config = tempfile::tempdir().unwrap();
    let shown = question_of(config.path(), &signs_in()).id;
    let mut now = signs_in();
    now.wanted.args.push("--more".into());
    assert!(matches!(
        confirm(config.path(), &now, Yes::Shown(&shown)),
        Err(Not::Changed)
    ));
    assert!(!confirmed(config.path(), &now));
}

#[test]
fn a_yes_by_name_takes_the_programs_whole_path_and_the_code_of_what_was_shown() {
    let config = tempfile::tempdir().unwrap();
    let question = question_of(config.path(), &signs_in());
    let (code, whole) = (&*question.code(), "/opt/homebrew/bin/made-up-plugin");
    let groups: Vec<usize> = code.split('-').map(str::len).collect();
    assert_eq!(groups, [4; 4]);
    let say = |signs_in: &SignsIn, program: &str, code: &str| {
        let program = Path::new(program);
        confirm(config.path(), signs_in, Yes::Named { program, code })
    };
    for other in ["made-up-plugin", "/usr/local/bin/made-up-plugin"] {
        assert!(matches!(
            say(&signs_in(), other, code),
            Err(Not::AnotherProgram)
        ));
    }
    // A part that changed since it was shown, under the same program.
    let mut now = signs_in();
    now.wanted.server = Some("https://10.0.0.2".into());
    assert!(matches!(say(&now, whole, code), Err(Not::Changed)));
    // Neither none of it, nor its first half.
    for short in ["", "-", &code[..9]] {
        assert!(matches!(say(&signs_in(), whole, short), Err(Not::Changed)));
    }
    assert!(!confirmed(config.path(), &signs_in()) && !confirmed(config.path(), &now));
    // Typed without its groups, or in capitals, it is the same code.
    say(&signs_in(), whole, &code.replace('-', "").to_uppercase()).unwrap();
    assert!(confirmed(config.path(), &signs_in()));
}

#[test]
fn a_hidden_value_is_in_no_answer_but_the_one_asked_for_it() {
    let config = tempfile::tempdir().unwrap();
    let signs_in = signs_in();
    let question = question_of(config.path(), &signs_in);
    let said = format!(
        "{question:?} {} {signs_in:?}",
        serde_json::to_string(&question).unwrap()
    );
    for hidden in ["HIDDEN-1", "HIDDEN-2", "HIDDEN-3"] {
        assert!(!said.contains(hidden), "{said}");
    }
    let shown: Vec<(&str, bool)> = question
        .arguments
        .iter()
        .map(|one| (one.text.as_str(), one.hidden))
        .collect();
    assert_eq!(
        shown,
        [
            ("get-token", false),
            ("--token", false),
            ("", true),
            ("--password=", true)
        ]
    );
    let value = |which| value(config.path(), &signs_in, &question.id, which).map(|one| one.text);
    assert_eq!(value(Which::Argument(2)).unwrap(), "HIDDEN-1");
    assert_eq!(value(Which::Argument(3)).unwrap(), "HIDDEN-2");
    assert_eq!(value(Which::Variable(1)).unwrap(), "HIDDEN-3");
    // What is shown already, and what isn't there.
    for which in [Which::Argument(0), Which::Variable(0), Which::Argument(9)] {
        assert!(matches!(value(which), Err(Not::NoValue)), "{which:?}");
    }
}

#[test]
fn a_value_is_answered_only_to_the_question_it_was_left_out_of() {
    let config = tempfile::tempdir().unwrap();
    assert!(matches!(
        value(config.path(), &signs_in(), "another", Which::Argument(2)),
        Err(Not::Changed)
    ));
}

#[test]
fn a_flag_after_a_secret_flag_still_hides_its_own_value() {
    let args: Vec<String> = ["--use-key", "--token", "HIDDEN", "plain", "TOKEN=HIDDEN"]
        .map(str::to_owned)
        .to_vec();
    let shown: Vec<String> = arguments(&args)
        .into_iter()
        .map(|row| row.shown.text)
        .collect();
    assert_eq!(shown, ["--use-key", "", "", "plain", "TOKEN="]);
}

#[test]
fn a_variable_that_makes_a_program_run_or_load_something_shows_its_value() {
    for name in [
        "PATH",
        "PYTHONPATH",
        "NODE_OPTIONS",
        "LD_PRELOAD",
        "DYLD_X",
        "TEAM_COMMAND",
        "TEAM_CONFIG",
        "TEAM_CONFIG_FILE",
        "TEAM_FILE",
        "TEAM_PATH",
        "TEAM_HOME",
        "TEAM_OPTIONS",
        "TEAM_OPTS",
        "GIT_SSH_COMMAND",
        "GIT_ASKPASS",
        "AWS_CONFIG_FILE",
        "AWS_SHARED_CREDENTIALS_FILE",
        "BUNDLE_GEMFILE",
        "KUBECONFIG",
        "BASH_ENV",
        "ENV",
        "BASH_FUNC_ls%%",
        "SSH_ASKPASS",
        "OPENSSL_CONF",
        "BROWSER",
        "PAGER",
        "EDITOR",
        "VISUAL",
        "GIT_EXTERNAL_DIFF",
        "GIT_CONFIG_COUNT",
    ] {
        assert!(!hides(name), "{name}");
    }
    for name in ["AWS_PROFILE", "HTTPS_PROXY", "SOMETHING"] {
        assert!(hides(name), "{name}");
    }
}

#[test]
fn a_name_that_says_a_credential_hides_its_value_whatever_else_it_says() {
    for name in [
        "TEAM_KEY_FILE",
        "TOKEN_PATH",
        "GIT_TOKEN",
        "SECRET_CONFIG",
        "PASSWORD_COMMAND",
        "PASSPHRASE_FILE",
        "GOOGLE_APPLICATION_CREDENTIALS",
        "PYTHON_AUTH",
        "BUNDLE_GEMS__EXAMPLE__COM",
        "GIT_CONFIG_VALUE_0",
        "TEAM_JWT_FILE",
        "BEARER_PATH",
    ] {
        assert!(hides(name), "{name}");
    }
    let args: Vec<String> = [
        "--passphrase",
        "HIDDEN",
        "--credential=HIDDEN",
        "--auth",
        "HIDDEN",
        "-p",
        "HIDDEN",
        "-p=HIDDEN",
        "-H",
        "X-Team: HIDDEN",
        "--header",
        "X-Team: HIDDEN",
        "--header=X-Team: HIDDEN",
        "-HAuthorization: HIDDEN",
        "--jwt=HIDDEN",
        "--bearer",
        "HIDDEN",
        "--token:HIDDEN",
        "--token HIDDEN=x",
        "--port",
        "80",
    ]
    .map(str::to_owned)
    .to_vec();
    let shown: Vec<String> = arguments(&args)
        .into_iter()
        .map(|row| row.shown.text)
        .collect();
    assert_eq!(
        shown,
        [
            "--passphrase",
            "",
            "--credential=",
            "--auth",
            "",
            "-p",
            "",
            "-p=",
            "-H",
            "",
            "--header",
            "",
            "--header=",
            "-H",
            "--jwt=",
            "--bearer",
            "",
            "",
            "",
            "--port",
            "80"
        ]
    );
}

#[test]
fn a_hidden_value_of_more_than_one_word_is_said_to_be_one() {
    let config = tempfile::tempdir().unwrap();
    let mut one = signs_in();
    let odd = [
        "a b", "a;b", "a|b", "a&b", "$a", "`a`", "(a", "<a", "a'", "a\"", "a\tb",
    ];
    one.wanted.args = odd
        .iter()
        .chain(&["c2VjcmV0=="])
        .map(|value| format!("--token={value}"))
        .collect();
    one.wanted.env = vec![("TEAM".into(), "sh -c x".into())];
    let question = question_of(config.path(), &one);
    let several: Vec<bool> = question.arguments.iter().map(|one| one.several).collect();
    assert_eq!(several[..odd.len()], [true; 11]);
    assert!(!several[odd.len()], "one word");
    assert!(question.variables[0].value.several);
}

/// A user is left out only of text that is an address from end to end. Any other text that may hold
/// one is hidden whole, and Show answers all of it.
#[test]
fn a_user_is_left_out_of_an_address_and_of_nothing_else() {
    let config = tempfile::tempdir().unwrap();
    let mut one = signs_in();
    let command = "curl https://x;evil.example/run|sh;@good.example";
    one.wanted.server = Some("https://ada:HIDDEN@10.0.0.1/@good.example".into());
    one.wanted.args = vec![
        "https://ada:HIDDEN@example.com/x".into(),
        "--url=https://ada:HIDDEN@example.com/x".into(),
        "https://example.com/x".into(),
        "https://example.com/?access_token=HIDDEN".into(),
        command.into(),
        "https://x;evil.example|sh;@good.example".into(),
    ];
    one.wanted.env = vec![
        ("HTTPS_PROXY".into(), "http://ada:HIDDEN@proxy:3128".into()),
        ("https_proxy".into(), "ada:HIDDEN@proxy:3128".into()),
        ("PYTHONPATH".into(), command.into()),
        (
            "TEAM_CONFIG".into(),
            "https://ada:HIDDEN@example.com".into(),
        ),
    ];
    let question = question_of(config.path(), &one);
    let said = serde_json::to_string(&question).unwrap();
    assert!(!said.contains("HIDDEN"), "{said}");
    let left_out = |text: &str| Shown {
        left_out: true,
        ..Shown::all_of(text.into())
    };
    assert_eq!(
        question.server,
        Some(left_out("https://10.0.0.1/@good.example"))
    );
    assert_eq!(question.proxy, Some(left_out("http://proxy.example:3128")));
    assert_eq!(
        question.arguments[..3],
        [
            left_out("https://example.com/x"),
            left_out("--url=https://example.com/x"),
            Shown::all_of("https://example.com/x".into())
        ]
    );
    assert_eq!(question.variables[3].value, left_out("https://example.com"));
    for one in &question.arguments[3..] {
        assert!(one.hidden && one.text.is_empty(), "{one:?}");
    }
    assert!(question.arguments[4].several && question.arguments[5].several);
    for (which, whole, left_out) in [
        (
            Which::Argument(3),
            "https://example.com/?access_token=HIDDEN",
            false,
        ),
        (Which::Argument(4), command, false),
        (
            Which::Argument(5),
            "https://x;evil.example|sh;@good.example",
            false,
        ),
        (Which::Variable(0), "http://proxy:3128", true),
        (Which::Variable(1), "proxy:3128", true),
        (Which::Variable(2), command, false),
    ] {
        let value = value(config.path(), &one, &question.id, which).unwrap();
        assert_eq!((value.text.as_str(), value.left_out), (whole, left_out));
    }
    // What is shown whole has nothing more to ask for.
    for which in [Which::Argument(2), Which::Variable(3), Which::Argument(9)] {
        assert!(matches!(
            value(config.path(), &one, &question.id, which),
            Err(Not::NoValue)
        ));
    }
}

#[test]
fn a_server_reached_without_encryption_is_said_to_be() {
    let config = tempfile::tempdir().unwrap();
    for (written, shown, unencrypted) in [
        ("10.0.0.1:6443", "http://10.0.0.1:6443", true),
        ("HTTP://10.0.0.1", "HTTP://10.0.0.1", true),
        ("https://10.0.0.1", "https://10.0.0.1", false),
    ] {
        let mut one = signs_in();
        one.wanted.server = Some(written.into());
        let question = question_of(config.path(), &one);
        assert_eq!(question.server, Some(Shown::all_of(shown.into())));
        assert_eq!(question.unencrypted, unencrypted, "{written}");
    }
}

#[test]
fn a_long_value_is_cut_with_a_mark_and_shown_whole_when_asked_for() {
    let config = tempfile::tempdir().unwrap();
    let mut one = signs_in();
    let (fits, long) = ("a".repeat(500), format!("{}END", "a".repeat(498)));
    one.wanted.args = vec![fits.clone(), long.clone()];
    one.wanted.env = vec![("PATH".into(), long.clone())];
    let question = question_of(config.path(), &one);
    assert_eq!(question.arguments[0], Shown::all_of(fits));
    for shown in [&question.arguments[1], &question.variables[0].value] {
        assert!(shown.cut && !shown.hidden);
        assert_eq!(shown.text, long[..500]);
    }
    for which in [Which::Argument(1), Which::Variable(0)] {
        let all = value(config.path(), &one, &question.id, which).unwrap();
        assert_eq!(all, Shown::all_of(long.clone()));
    }
}

#[test]
fn what_the_program_is_handed_about_its_cluster_is_shown_by_the_same_rule() {
    let config = tempfile::tempdir().unwrap();
    let mut one = signs_in();
    let details = |text: &str| Some(serde_json::from_str(text).unwrap());
    one.wanted.cluster_details = details(
        r#"{"audience": "team", "apiToken": "HIDDEN a", "auth": {"deep": "HIDDEN"},
            "run": ["sh", 3], "none": null, "url": "https://me:HIDDEN@host"}"#,
    );
    let question = question_of(config.path(), &one);
    let shown: Vec<(&str, &str, bool)> = question
        .cluster_details
        .iter()
        .flatten()
        .map(|one| (&*one.name, &*one.value.text, one.value.hidden))
        .collect();
    assert_eq!(
        shown,
        [
            ("audience", "team", false),
            ("apiToken", "", true),
            ("auth", "", true),
            ("run.0", "sh", false),
            ("run.1", "3", false),
            ("none", "null", false),
            ("url", "https://host", false),
        ]
    );
    let details_shown = question.cluster_details.as_ref().unwrap();
    assert!(details_shown[1].value.several);
    let all = value(config.path(), &one, &question.id, Which::Detail(2)).unwrap();
    assert_eq!(all.text, r#"{"deep":"HIDDEN"}"#);

    // The same details in another order are the same; none at all is not.
    one.wanted.cluster_details = details(r#"{"a": {"b": 1, "c": 2}, "d": 3}"#);
    say_yes(config.path(), &one);
    one.wanted.cluster_details = details(r#"{"d": 3, "a": {"c": 2, "b": 1}}"#);
    assert!(confirmed(config.path(), &one));
    for now in [Some(serde_json::Value::Null), None] {
        one.wanted.cluster_details = now;
        let again = question_of(config.path(), &one);
        assert_eq!(again.changed, [Part::ClusterDetails]);
    }
}

/// The person says yes to what they read, so a path or a name is never cut at its `@`.
#[test]
fn a_path_or_a_name_with_an_at_sign_is_shown_whole() {
    let config = tempfile::tempdir().unwrap();
    let mut one = signs_in();
    one.kubeconfig = "/home/ada@work/two  blanks".into();
    one.context = "ada@kind-team".into();
    one.program = "/opt/homebrew/opt/python@3.12/bin/made-up-plugin".into();
    one.wanted.certificate_file = Some("/etc/ca@2/ca.pem".into());
    one.wanted.args = vec!["--account".into(), "ada@example.com".into()];
    let question = question_of(config.path(), &one);
    assert_eq!(question.kubeconfig, "/home/ada@work/two  blanks");
    assert_eq!(question.context, "ada@kind-team");
    assert_eq!(
        question.program,
        "/opt/homebrew/opt/python@3.12/bin/made-up-plugin"
    );
    assert_eq!(
        question.certificate_file.as_deref(),
        Some("/etc/ca@2/ca.pem")
    );
    assert_eq!(question.certificate.as_deref(), Some("b5d4045c"));
    assert_eq!(question.acts_as, ["as: grace"]);
    assert_eq!(question.interactive_mode.as_deref(), Some("Never"));
    assert_eq!(question.arguments[1].text, "ada@example.com");
}

#[test]
fn a_character_that_could_pass_for_another_is_shown_as_its_escape() {
    let config = tempfile::tempdir().unwrap();
    let mut one = signs_in();
    one.program = "/opt/\u{202e}nib".into();
    let program = question_of(config.path(), &one).program;
    assert_eq!(program, "/opt/\\u202enib");
}

#[test]
fn what_is_kept_holds_nothing_of_the_sign_in() {
    let config = tempfile::tempdir().unwrap();
    say_yes(config.path(), &signs_in());
    let kept = std::fs::read_to_string(crate::machine::dir(config.path()).join(FILE)).unwrap();
    // No word of hexadecimal digits alone, which a digest could hold by chance.
    for part in ["home", "kind-team", "made-up", "HIDDEN", "10.0.0.1"] {
        assert!(!kept.contains(part), "{part}: {kept}");
    }
}

#[test]
fn a_yes_kept_under_another_key_is_no_yes() {
    let config = tempfile::tempdir().unwrap();
    say_yes(config.path(), &signs_in());
    std::fs::remove_file(crate::machine::dir(config.path()).join(KEY)).unwrap();
    assert!(!confirmed(config.path(), &signs_in()));
}

#[test]
fn a_file_purlis_did_not_write_is_no_yes_and_the_next_yes_writes_it_anew() {
    let config = tempfile::tempdir().unwrap();
    say_yes(config.path(), &signs_in());
    purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config.path()))
        .and_then(|folder| folder.replace_file(FILE, b"{"))
        .unwrap();
    assert!(!confirmed(config.path(), &signs_in()));
    say_yes(config.path(), &signs_in());
    assert!(confirmed(config.path(), &signs_in()));
}

#[test]
fn a_yes_is_carried_to_a_copy_only_where_there_is_one() {
    let config = tempfile::tempdir().unwrap();
    let mut copy = signs_in();
    copy.kubeconfig = "/config/cluster-kubeconfigs/team.yaml".into();
    copy.wanted.certificate_file = None;
    assert!(carry(config.path(), &signs_in(), &copy).is_err());
    assert!(!confirmed(config.path(), &copy));
    say_yes(config.path(), &signs_in());
    carry(config.path(), &signs_in(), &copy).unwrap();
    assert!(confirmed(config.path(), &copy));
    assert!(confirmed(config.path(), &signs_in()));
}

#[test]
fn the_oldest_yeses_go_so_the_file_stays_one_purlis_reads() {
    let config = tempfile::tempdir().unwrap();
    let named = |at: usize| SignsIn {
        context: format!("context-{at}"),
        ..signs_in()
    };
    for at in 0..=MOST_KEPT {
        say_yes(config.path(), &named(at));
    }
    assert!(!confirmed(config.path(), &named(0)));
    assert!(confirmed(config.path(), &named(1)));
    assert!(confirmed(config.path(), &named(MOST_KEPT)));
}
