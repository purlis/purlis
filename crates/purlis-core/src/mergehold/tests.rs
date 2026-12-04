// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

/// The key's parts are checked as they are made and as they are read off the wire: a command,
/// a URL or a short commit is never a merge's key.
#[test]
fn a_merges_key_is_checked_as_it_is_made_and_read() {
    for repo in ["o/r", "group/sub/project", "my.org/re_po-1"] {
        assert!(Repo::try_from(repo).is_ok(), "{repo}");
    }
    for repo in [
        "r",
        "o/r; rm -rf ~",
        "o/../r",
        "https://github.com/o/r",
        "o//r",
        "o/r/",
    ] {
        assert!(Repo::try_from(repo).is_err(), "{repo}");
    }
    assert!(HeadSha::try_from("0123456789abcdef0123456789abcdef01234567").is_ok());
    for head in [
        "0123456",
        "0123456789ABCDEF0123456789ABCDEF01234567",
        "HEAD",
    ] {
        assert!(HeadSha::try_from(head).is_err(), "{head}");
    }
    let wire =
        r#"{"repo":"o/r; id","number":12,"head":"0123456789abcdef0123456789abcdef01234567"}"#;
    assert!(serde_json::from_str::<MergeKey>(wire).is_err());
}

/// A value flag's value is never read as the request's number, and a repo flag that names no
/// repo leaves the request unread.
#[test]
fn a_merges_request_is_read_past_its_flags() {
    let read = |cmd: &str| held(cmd);
    assert_eq!(
        read("gh pr merge --subject 7 12 --repo=o/r"),
        Some(Held::Request(Request {
            repo: Some(Repo::try_from("o/r").unwrap()),
            number: 12,
            act: LandAs::Merge,
        }))
    );
    assert_eq!(read("gh pr merge -R 'o/r; id' 12"), Some(Held::Unreadable));
    assert_eq!(read("gh pr merge feature-branch"), Some(Held::Unreadable));
}

/// Q239 (S3): the hook's refusal is a hold only where the app confirmed it holds the ask, and
/// the chat is told the person is asked only then; every other answer is a block, and says
/// nobody was asked.
#[test]
fn a_held_merge_is_a_hold_only_where_the_app_confirmed_its_ask() {
    let request = Held::Request(Request {
        repo: None,
        number: 12,
        act: LandAs::Merge,
    });
    let held = AppSaid::Held("The person is asked in Asks to merge request 12.");
    assert_eq!(reason(&request, &held), REASON);
    assert!(refusal(&request, &held).contains("The person is asked"));
    for app in [
        AppSaid::Refused("chat 4 is not one this app has open."),
        AppSaid::Unheard,
    ] {
        assert_eq!(reason(&request, &app), REASON_NOT_ASKED, "{app:?}");
        let said = refusal(&request, &app);
        assert!(
            said.contains("nobody was asked") || said.contains("Nobody was asked"),
            "{said}"
        );
        assert!(!said.contains("The person is asked"), "{said}");
    }
    assert_eq!(reason(&Held::Unreadable, &held), REASON_UNREADABLE);
}

/// Q239 (S8): a repo is the project's only where its inventory, read as `inventory::load` reads
/// it, lists it on the same forge, host and path; a link that takes the inventory out of the
/// project lists nothing.
#[test]
fn a_repo_is_the_projects_only_on_its_listed_host_and_path() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("inventory")).unwrap();
    let row = |web: &str| serde_json::json!({"path_with_namespace": "o/r", "forge": "github", "web_url": web});
    let write = |rows: Vec<serde_json::Value>| {
        std::fs::write(
            crate::inventory::path(root),
            serde_json::json!({"repos": rows}).to_string(),
        )
        .unwrap();
    };
    let github = crate::forge::Forge::default_of(crate::forge::Kind::GitHub);
    write(vec![row("https://github.com/o/r")]);
    assert!(listed_in(root, &github, "o/r"));
    assert!(!listed_in(root, &github, "o/other"));
    let elsewhere = crate::forge::Forge {
        kind: crate::forge::Kind::GitHub,
        host: "git.example.com".to_owned(),
    };
    assert!(
        !listed_in(root, &elsewhere, "o/r"),
        "same path, another host"
    );
    write(vec![row("")]);
    assert!(
        !listed_in(root, &github, "o/r"),
        "a row with no address names no host"
    );

    let outside = tempfile::tempdir().unwrap();
    std::fs::write(
        outside.path().join("repos.json"),
        serde_json::json!({"repos": [row("https://github.com/o/r")]}).to_string(),
    )
    .unwrap();
    std::fs::remove_dir_all(root.join("inventory")).unwrap();
    std::os::unix::fs::symlink(outside.path(), root.join("inventory")).unwrap();
    assert!(
        !listed_in(root, &github, "o/r"),
        "a linked inventory lists nothing"
    );
}

/// Q239: `purlis change land` is held in a chat the app started, and its refusal says what it
/// is, a landing the person does now, not a `gh pr merge` it never ran.
#[test]
fn a_change_land_is_held_and_told_it_is_the_persons_now() {
    for cmd in [
        "purlis change land api-2",
        "charter change land api-2 --repo api",
    ] {
        assert_eq!(held(cmd), Some(Held::Land), "{cmd}");
        let said = refusal(&Held::Land, &AppSaid::Unheard);
        assert!(said.contains("`purlis change land`"), "{said}");
        assert!(said.contains("nobody was asked"), "{said}");
        assert!(!said.contains("cannot tell which request"), "{said}");
        assert_eq!(reason(&Held::Land, &AppSaid::Unheard), REASON_UNREADABLE);
    }
}

/// The head a merge ask's forge read is of, in [`the_ruleset_check_uses_the_apps_forge_login_not_the_chats_token`].
const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";

/// A transport that answers `exchanges`, as the forge contract's recordings do.
fn recorded(exchanges: serde_json::Value) -> std::sync::Arc<crate::forge::recorded::Recorded> {
    let text = serde_json::json!({"source": "GitHub REST API version 2022-11-28: pulls, checks, \
                                             commits' status, and rules for a branch",
                                  "exchanges": exchanges});
    std::sync::Arc::new(crate::forge::recorded::Recorded::parse(&text.to_string()).unwrap())
}

/// A chat's token: it answers nothing, and keeps every request it was sent.
#[derive(Debug, Default)]
struct ChatsToken {
    asked: Mutex<Vec<crate::forge::transport::Call>>,
}

impl crate::forge::transport::Transport for ChatsToken {
    fn send(
        &self,
        _forge: &crate::forge::Forge,
        call: &crate::forge::transport::Call,
    ) -> Result<crate::forge::transport::Reply, crate::forge::transport::NoAnswer> {
        self.asked.lock().unwrap().push(call.clone());
        Err(crate::forge::transport::NoAnswer::Refused(
            "a chat's token".to_owned(),
        ))
    }

    fn check_auth(&self, _forge: &crate::forge::Forge) -> Result<(), crate::forge::ForgeError> {
        Ok(())
    }
}

/// One transport for a person's call, the app's own login, and another for a chat's, its token.
struct Logins {
    app: std::sync::Arc<crate::forge::recorded::Recorded>,
    chat: std::sync::Arc<ChatsToken>,
}

impl crate::forge::backend::Transports for Logins {
    fn for_caller(
        &self,
        caller: &crate::forge::backend::Caller,
    ) -> Result<std::sync::Arc<dyn crate::forge::transport::Transport>, crate::forge::ForgeError>
    {
        Ok(if caller.is_a_chat() {
            self.chat.clone()
        } else {
            self.app.clone()
        })
    }
}

/// R-146: a merge ask's forge read asks whether a ruleset protects the request's base with the
/// app's own login, and nothing of it goes through a chat's.
#[test]
fn the_ruleset_check_uses_the_apps_forge_login_not_the_chats_token() {
    use serde_json::json;
    let get = |path: &str, out: serde_json::Value| {
        json!({"call": {"endpoint": {"rest": {"method": null, "path": path}}, "fields": []},
               "reply": {"code": 0, "out": out.to_string(), "err": ""}})
    };
    let pulls = json!({"number": 12, "title": "Add the parser", "user": {"login": "octo"},
                       "head": {"sha": HEAD},
                       "base": {"ref": "main", "repo": {"allow_merge_commit": true}}});
    let runs = json!({"total_count": 1, "check_runs": [{"id": 4, "status": "completed",
                                                        "conclusion": "success"}]});
    let status = json!({"state": "success", "total_count": 0, "statuses": []});
    let rules = json!([{"type": "pull_request", "ruleset_source_type": "Repository",
                        "ruleset_source": "o/r", "ruleset_id": 42}]);
    let logins = std::sync::Arc::new(Logins {
        app: recorded(json!([
            get("repos/o/r/pulls/12", pulls),
            get(
                &format!("repos/o/r/commits/{HEAD}/check-runs?per_page=100"),
                runs
            ),
            get(
                &format!("repos/o/r/commits/{HEAD}/status?per_page=100"),
                status
            ),
            get("repos/o/r/rules/branches/main", rules),
        ])),
        chat: std::sync::Arc::default(),
    });
    let backend =
        crate::forge::Forge::default_of(crate::forge::Kind::GitHub).backend_for(logins.clone());

    let read = read(
        std::sync::Arc::from(backend),
        "o/r",
        12,
        THE_FORGE_IS_READ_WITHIN,
        40,
    )
    .expect("the forge was read");

    assert_eq!(read.facts.ruleset, Ruleset::Protects);
    assert!(
        logins.app.unspent().is_empty(),
        "the app's login was asked everything, the ruleset too: {:?}",
        logins.app.unspent()
    );
    let asked = logins.chat.asked.lock().unwrap();
    assert!(asked.is_empty(), "a chat's token was used: {asked:?}");
}

/// The GitHub exchanges of request 12 of `o/r` at [`HEAD`], into `main`: the request, its
/// checks (one passed run, no statuses), and the `rules` reply for `main`.
fn request_12(rules: serde_json::Value) -> serde_json::Value {
    use serde_json::json;
    let get = |path: &str, out: serde_json::Value| {
        json!({"call": {"endpoint": {"rest": {"method": null, "path": path}}, "fields": []},
               "reply": {"code": 0, "out": out.to_string(), "err": ""}})
    };
    let pulls = json!({"number": 12, "title": "Add the parser", "user": {"login": "octo"},
                       "head": {"sha": HEAD},
                       "base": {"ref": "main", "repo": {"allow_merge_commit": true}}});
    let runs = json!({"total_count": 1, "check_runs": [{"id": 4, "status": "completed",
                                                        "conclusion": "success"}]});
    let status = json!({"state": "success", "total_count": 0, "statuses": []});
    let mut rules_exchange = get("repos/o/r/rules/branches/main", json!([]));
    rules_exchange["reply"] = rules;
    json!([
        get("repos/o/r/pulls/12", pulls),
        get(
            &format!("repos/o/r/commits/{HEAD}/check-runs?per_page=100"),
            runs
        ),
        get(
            &format!("repos/o/r/commits/{HEAD}/status?per_page=100"),
            status
        ),
        rules_exchange,
    ])
}

/// The app's login over `recorded`, where a call whose path holds `slow` is answered only
/// after `late`.
struct Slow {
    recorded: std::sync::Arc<crate::forge::recorded::Recorded>,
    slow: &'static str,
    late: std::time::Duration,
}

impl crate::forge::transport::Transport for Slow {
    fn send(
        &self,
        forge: &crate::forge::Forge,
        call: &crate::forge::transport::Call,
    ) -> Result<crate::forge::transport::Reply, crate::forge::transport::NoAnswer> {
        if format!("{call:?}").contains(self.slow) {
            std::thread::sleep(self.late);
        }
        self.recorded.send(forge, call)
    }

    fn check_auth(&self, _forge: &crate::forge::Forge) -> Result<(), crate::forge::ForgeError> {
        Ok(())
    }
}

/// A GitHub backend over `transport`, as the app's login.
fn github_over(
    transport: std::sync::Arc<dyn crate::forge::transport::Transport>,
) -> Box<dyn crate::forge::backend::ForgeBackend> {
    crate::forge::Forge::default_of(crate::forge::Kind::GitHub).backend_over(transport)
}

/// Q248: the head alone gates a merge ask. Checks the forge is slow to give are unknown, and
/// the ask is still raised, at the head and with the ruleset the forge did give, in time.
#[test]
fn a_slow_checks_read_is_unknown_and_the_ask_is_still_raised() {
    let rules = serde_json::json!({"code": 0, "err": "", "out": serde_json::json!(
        [{"type": "pull_request", "ruleset_source_type": "Repository", "ruleset_source": "o/r",
          "ruleset_id": 42}]).to_string()});
    let backend = github_over(std::sync::Arc::new(Slow {
        recorded: recorded(request_12(rules)),
        slow: "check-runs",
        late: THE_FORGE_IS_READ_WITHIN * 3,
    }));
    let started = std::time::Instant::now();

    let read = read(
        std::sync::Arc::from(backend),
        "o/r",
        12,
        THE_FORGE_IS_READ_WITHIN,
        40,
    )
    .expect("the head was read in time");

    assert!(
        started.elapsed() < THE_FORGE_IS_READ_WITHIN * 2,
        "the read waited for the late checks: {:?}",
        started.elapsed()
    );
    assert_eq!(read.facts.checks.ci, crate::forge::checks::Ci::Unknown);
    assert_eq!(read.facts.ruleset, Ruleset::Protects);
    let holds = Holds::default();
    let key = MergeKey {
        repo: Repo::try_from("o/r").unwrap(),
        number: 12,
        head: HeadSha::try_from(read.at.sha.as_str()).unwrap(),
        base: Base::try_from(read.at.base.as_str()).unwrap(),
    };
    let resolve = |_: &Request| Ok((key.clone(), read.facts.clone()));
    let request = Request {
        repo: None,
        number: 12,
        act: LandAs::Merge,
    };
    let (_, raised) = asked(&holds, 4, &request, &resolve, 40).expect("asked");
    assert_eq!(raised, Raised::New);
    assert_eq!(
        holds.every()[0].facts.checks.ci,
        crate::forge::checks::Ci::Unknown
    );
}

/// A ruleset read the forge fails is unknown, in its words, never none.
///
/// A pin (Q208, Q252): it was never seen red, since the read already kept the forge's error.
/// The mutation it catches is mapping the rules call's `Err` to none, `Ok(Err(_)) =>
/// Ruleset::None` in `read`, or a `ruleset_protects` that reads a failed rules call as
/// `Ok(false)`.
#[test]
fn a_failed_ruleset_read_is_unknown_never_none() {
    let refused = serde_json::json!({"code": 1, "status": 500,
        "out": "{\"message\": \"Server Error\"}", "err": "gh: Server Error (HTTP 500)"});
    let backend = github_over(recorded(request_12(refused)));

    let read = read(
        std::sync::Arc::from(backend),
        "o/r",
        12,
        THE_FORGE_IS_READ_WITHIN,
        40,
    )
    .expect("the head was read");

    let Ruleset::Unknown(why) = &read.facts.ruleset else {
        panic!("{:?}", read.facts.ruleset);
    };
    assert!(why.contains("Server Error"), "{why}");
}

/// #6960 (d): a line that is one merge asking for its help, by a literal `--help` or `-h`
/// before any `--`, or `gh help pr merge` / `glab help mr merge`, is no merge.
#[test]
fn a_merge_help_is_not_a_merge() {
    for cmd in [
        "gh pr merge --help",
        "gh pr merge -h",
        "gh pr merge 12 --help",
        "gh pr merge --squash -h",
        "glab mr merge --help",
        "glab mr merge -h",
        "glab mr accept --help",
        "gh help pr merge",
        "glab help mr merge",
        "env GH_PAGER=cat gh pr merge --help",
        "gh pr merge 12 --squash --delete-branch -h",
        "gh pr merge 12 -s -d --help",
        "glab mr merge 12 -y -s -h",
    ] {
        assert_eq!(held(cmd), None, "{cmd}");
    }
}

/// #6960 (d): anything but a literal help token before `--` is still read as a merge: a branch
/// named `help`, a `--help` past `--`, a `--help` that is a flag's value, a help joined to
/// another command.
#[test]
fn gh_pr_merge_help_on_a_branch_named_help_is_still_held() {
    for cmd in [
        "gh pr merge help",
        "glab mr merge help",
        "gh pr merge -- --help",
        "gh pr merge 12 --body --help",
        "gh pr merge 12 -t -h",
        "gh pr merge 12 --body=--help",
        "gh pr merge --help; gh pr merge 12",
        "gh pr merge --help && gh pr merge 12",
        // A short-flag cluster gives its last value-taking flag the next argument (pflag), so
        // `-h` is a subject or a body here and the request is merged.
        "gh pr merge 12 -st -h",
        "gh pr merge 12 -db -h",
        "glab mr merge 12 -ym -h",
        "gh pr merge 12 -{s,t} -h",
        "gh pr merge 12 $X -h",
        // Only a known boolean flag of the command, spelled singly, stands beside a help.
        "gh pr merge 12 -t x -h",
        "gh pr merge 12 --subject=x -h",
        "glab mr merge 12 -m -h",
        "gh pr merge 12 -R o/r -h",
        "gh pr merge 12 `x` -h",
        "gh pr merge 1* -h",
        "gh pr merge 1? -h",
        "xargs gh pr merge -h",
        "echo 12 | xargs gh pr merge -h",
    ] {
        assert!(held(cmd).is_some(), "{cmd} is not held");
    }
    assert_eq!(
        held("gh pr merge 12 --body=--help"),
        Some(Held::Request(Request {
            repo: None,
            number: 12,
            act: LandAs::Merge,
        }))
    );
}

/// The refusal's commands with `<number>` filled in, each a backticked span of `said`.
fn commands_named(said: &str) -> Vec<String> {
    said.split('`')
        .skip(1)
        .step_by(2)
        .map(|form| form.replace("<number>", "12"))
        .collect()
}

/// #6960: `Held::Unreadable`'s refusal names only forms that, run on their own, are held as one
/// request, which asks the person.
#[test]
fn the_unreadable_merge_refusal_names_a_form_that_is_asked() {
    let said = refusal(&Held::Unreadable, &AppSaid::Unheard);
    let named = commands_named(&said);
    assert!(!named.is_empty(), "{said}");
    for cmd in named {
        assert_eq!(
            held(&cmd),
            Some(Held::Request(Request {
                repo: None,
                number: 12,
                act: LandAs::Merge,
            })),
            "{cmd}, named in: {said}"
        );
    }
    assert!(said.contains("A yes in this chat merges nothing"), "{said}");
    assert!(said.contains("press of Merge in Asks"), "{said}");
}

/// #6960 (c): every refusal names exactly the commands its ways out list, and no other, and each
/// is held as one request, which asks; every refusal says a yes in the chat merges nothing.
/// `Held::Land`'s words are ticket 68's, so only its commands are checked here.
#[test]
fn every_refusal_names_only_the_commands_of_its_ways_out() {
    let request = Held::Request(Request {
        repo: None,
        number: 12,
        act: LandAs::Merge,
    });
    for held_ in [request, Held::Unreadable, Held::Land] {
        for app in [
            AppSaid::Held("The person is asked in Asks to merge request 12."),
            AppSaid::Refused("chat 4 is not one this app has open."),
            AppSaid::OtherBuild,
            AppSaid::OlderApp,
            AppSaid::Unheard,
        ] {
            let said = refusal(&held_, &app);
            let forms: Vec<String> = ways_out(&held_, &app)
                .iter()
                .flat_map(|way| way.forms())
                .map(|form| form.replace("<number>", "12"))
                .collect();
            for cmd in commands_named(&said) {
                if held_ == Held::Land && cmd == "purlis change land" {
                    continue;
                }
                assert!(forms.contains(&cmd), "{cmd} is no way out of: {said}");
            }
            for cmd in &forms {
                assert!(
                    matches!(held(cmd), Some(Held::Request(_))),
                    "{cmd} is not asked"
                );
            }
            if held_ != Held::Land {
                assert!(said.contains("A yes in this chat merges nothing"), "{said}");
            }
        }
    }
}

/// #7177: a refusal reads as sentences: the app's words end in a full stop before what follows
/// them, and the other-build refusals name a restart of purlis, never a new chat.
#[test]
fn a_refusal_ends_the_apps_words_with_a_full_stop_and_names_a_restart() {
    let request = Held::Request(Request {
        repo: None,
        number: 12,
        act: LandAs::Merge,
    });
    for why in [
        "the app could not read this line: it is from a purlis this app does not know",
        "chat 4 is not one this app has open.",
    ] {
        let said = refusal(&request, &AppSaid::Refused(why));
        assert!(
            said.contains(&format!("{}. Ask the person", why.trim_end_matches('.'))),
            "{said}"
        );
    }
    // A new chat is no way out: the same app starts it with the same binary (#7177).
    for app in [AppSaid::OtherBuild, AppSaid::OlderApp] {
        let said = refusal(&request, &app);
        assert!(!said.contains("start a new chat"), "{said}");
        assert!(said.contains("restart purlis"), "{said}");
    }
    let said = refusal(&request, &AppSaid::OlderApp);
    assert!(
        said.contains("purlis was updated on disk but the running app is older: restart purlis"),
        "{said}"
    );
    assert!(said.contains("then run the same line again"), "{said}");
    assert!(!said.contains("update the purlis plugin"), "{said}");
    assert!(refusal(&request, &AppSaid::OtherBuild).contains("update the purlis plugin"));
}

/// #7177: `glab mr merge <n>` reaches the request with the right number and repo under each
/// flag glab merges with, alone and combined: a boolean flag never hides the number, and a value
/// flag's value (`--sha`) is never read as it.
#[test]
fn a_glab_merge_is_read_to_its_request_under_each_of_its_flags() {
    let sha = "0123456789abcdef0123456789abcdef01234567";
    let ask = |repo: Option<&str>, number: u64| {
        Some(Held::Request(Request {
            repo: repo.map(|repo| Repo::try_from(repo).unwrap()),
            number,
            act: LandAs::Merge,
        }))
    };
    for (cmd, repo) in [
        ("glab mr merge 7", None),
        ("glab mr merge 7 -R grp/sub/api", Some("grp/sub/api")),
        ("glab mr merge -R grp/sub/api 7", Some("grp/sub/api")),
        ("glab mr merge 7 --repo grp/sub/api", Some("grp/sub/api")),
        ("glab mr merge 7 --repo=grp/sub/api", Some("grp/sub/api")),
        ("glab mr merge 7 --squash", None),
        ("glab mr merge --squash 7", None),
        ("glab mr merge 7 --remove-source-branch", None),
        ("glab mr merge 7 --yes", None),
        ("glab mr merge 7 -y", None),
        (&format!("glab mr merge 7 --sha {sha}"), None),
        (&format!("glab mr merge --sha {sha} 7"), None),
        (&format!("glab mr merge --sha={sha} 7"), None),
        (
            &format!(
                "glab mr merge 7 -R grp/sub/api --squash --remove-source-branch --sha {sha} --yes"
            ),
            Some("grp/sub/api"),
        ),
        (
            &format!(
                "glab mr merge --yes --sha {sha} --squash -R grp/sub/api 7 --remove-source-branch"
            ),
            Some("grp/sub/api"),
        ),
        ("glab mr accept 7 --squash --yes", None),
    ] {
        assert_eq!(held(cmd), ask(repo, 7), "{cmd}");
    }
}

/// #7246: bash 5.3 runs `${ cmd; }` and `${| cmd; }` inside double quotes as it does outside
/// them, so the merge in one is a merge the hold reads, as it reads one in `"$( … )"`.
#[test]
fn a_merge_in_a_double_quoted_bash_5_3_substitution_is_held() {
    // A merge inside a quoted substitution is held as one purlis cannot name the request of, as
    // `"$(gh pr merge 12)"` is.
    assert_eq!(held(r#"echo "$(gh pr merge 12)""#), Some(Held::Unreadable));
    for cmd in [
        r#"echo "${ gh pr merge 12; }""#,
        r#"x="${| gh pr merge 12; }""#,
        "x=\"${\ngh pr merge 12\n}\"",
        r#"echo "a ${ echo "b"; gh pr merge 12; } c""#,
        r#"echo "${ { true; }; gh pr merge 12; }""#,
        // Read widely: the shell refuses these, and a guard that reads them only holds more.
        r#"echo "${;gh pr merge 12; }""#,
        // A program the quoted substitution prints.
        r#""${ echo gh; }" pr merge 12"#,
        r#"echo "${ echo } ; gh pr merge 12; }""#,
        r#"echo "$( echo "${ gh pr merge 12; }" )""#,
        r#"echo "${ echo "${ gh pr merge 12; }"; }""#,
        "x=$(cat <<EOF\n\"${ gh pr merge 12; }\"\nEOF\n)",
        "echo \"$\\\n{ gh pr merge 12; }\"",
    ] {
        assert_eq!(held(cmd), Some(Held::Unreadable), "{cmd}");
    }
    // One that never closes is read as unreadable, not as nothing.
    for cmd in [r#"echo "${ true; ""#, "echo \"${ true; \" x"] {
        assert!(
            crate::floorguard::release_floor_reason(cmd, true).is_some(),
            "{cmd}"
        );
    }
}

/// A quoted parameter expansion is no substitution: nothing in it is read as a command.
#[test]
fn a_quoted_parameter_expansion_is_not_a_bash_5_3_substitution() {
    for cmd in [
        r#"echo "${TITLE}""#,
        r#"echo "${#}${1}""#,
        r#"echo "${TITLE:-x}""#,
        r#"echo "${arr[@]}" "${!ref}" "${*}${@}${?}${$}${-}${_x}""#,
        r#"echo '${ gh pr merge 12; }'"#,
    ] {
        assert_eq!(held(cmd), None, "{cmd}");
        assert_eq!(
            crate::floorguard::release_floor_reason(cmd, true),
            None,
            "{cmd}"
        );
    }
}

/// #7250, round 2: a `}` that is a plain word closes nothing, so the merge after it is read. The
/// `&`, `|` and `(` of a redirection, an array or a `[[ … ]]` start no command.
#[test]
fn a_funsub_close_is_read_only_where_bash_closes_it() {
    for cmd in [
        r#"echo "${ echo >& } ; gh pr merge 12; }""#,
        r#"echo "${ echo >| } ; gh pr merge 12; }""#,
        r#"echo "${ a=( } ); gh pr merge 12; }""#,
        r#"echo "${ [[ x == y || } == z ]]; gh pr merge 12; }""#,
        // The neighbours: a `<&`, an `&>`, a subshell, a function body and a `[[ … ]]` that ends.
        r#"echo "${ cat <& } ; gh pr merge 12; }""#,
        r#"echo "${ echo &> } ; gh pr merge 12; }""#,
        r#"echo "${ ( } ); gh pr merge 12; }""#,
        r#"echo "${ f() { true; }; gh pr merge 12; }""#,
        r#"echo "${ [[ a && b ]]; gh pr merge 12; }""#,
        r#"echo "${ echo >&2; gh pr merge 12; }""#,
        // One that does not close is refused, not half read.
        r#"echo "${ [[ x == y ; gh pr merge 12; }""#,
    ] {
        assert_eq!(held(cmd), Some(Held::Unreadable), "{cmd}");
    }
}

/// #7250, round 2: a `${` inside single quotes, or escaped, is text, so a regex that holds one is
/// no substitution.
#[test]
fn a_quoted_or_escaped_dollar_brace_is_no_funsub() {
    for cmd in [
        "sed 's/${[a-z]*}/x/' f",
        r"grep -E '\${[A-Z_]+}' f",
        r"grep -rn '\${\*}' src",
        "grep -c '${.*}' f",
        r"grep -c \${.*} f",
        "sed $'s/${[a-z]*}/x/' f",
    ] {
        assert_eq!(held(cmd), None, "{cmd}");
        assert_eq!(
            crate::floorguard::release_floor_reason(cmd, true),
            None,
            "{cmd}"
        );
    }
    // Quoted by single quotes inside double quotes is not quoted at all.
    assert_eq!(
        held(r#"echo "'${ gh pr merge 12; }'""#),
        Some(Held::Unreadable)
    );
}

/// A `gh api` / `glab api` read inside a substitution is read as one at the top of a line
/// (#7092, #7195): the reported shape, two GETs in `$(...)` joined by `[ -z ] &&`, is no merge.
#[test]
fn a_plain_api_read_inside_a_substitution_is_no_merge() {
    for cmd in [
        r#"P=$(glab api "projects/:id/pipelines?ref=main&per_page=1" | head -1); [ -z "$P" ] && P=$(glab api "projects/:id/pipelines?per_page=1" | head -1); echo "$P""#,
        "P=`glab api projects/:id/pipelines | head -1`; [ -z \"$P\" ] && P=`glab api projects/:id/pipelines | head -1`",
        "P=$(gh api repos/o/r/actions/runs --jq '.workflow_runs[0].id'); [ -z \"$P\" ] && P=$(gh api -X GET repos/o/r/actions/runs)",
        // The variable is quoted: in bash and dash an unquoted variable from a forge answer is
        // split and globbed (`mer*` can match a file named `merge -XPUT`), so only the quoted
        // form is the readable one (round 9).
        r#"for id in $(gh api repos/o/r/pulls --jq '.[].number'); do gh api "repos/o/r/pulls/$id"; done"#,
    ] {
        assert_eq!(held(cmd), None, "{cmd}");
    }
}

/// What a substitution holds stays held: a write whose endpoint the shell builds, a write whose
/// method or body the guard cannot read, a merge path or command, and a merge run through `eval`
/// or `bash -c`.
#[test]
fn a_write_or_a_merge_inside_a_substitution_is_held() {
    for cmd in [
        "P=$(gh api -X POST repos/o/r/issues/$N/comments -f body=x)",
        "P=$(glab api -X POST projects/:id/pipeline/$X)",
        "P=$(gh api -X $M repos/o/r/pulls/5)",
        "P=$(gh api --input f.json repos/o/r/pulls/5)",
        "P=$(gh api -X POST repos/o/r/issues/$(cat n)/comments -f body=x)",
        "P=$(glab api -X PUT projects/:id/merge_requests/5/merge)",
        "P=$(gh api repos/o/r/pulls/5/merge -X PUT); echo $P",
        "P=$(gh pr merge 5)",
        "P=$(eval gh pr merge 5)",
        "P=$(bash -c 'gh pr merge 5')",
    ] {
        assert!(held(cmd).is_some(), "{cmd}");
    }
}

/// How long a test waits for another thread before it fails.
const WAIT: std::time::Duration = std::time::Duration::from_secs(10);

/// A forge whose enqueue says it has begun, waits for the test to let it answer, then refuses.
struct SlowQueue {
    began: std::sync::Mutex<std::sync::mpsc::Sender<()>>,
    answer: std::sync::Mutex<std::sync::mpsc::Receiver<()>>,
}

impl MergeForge for SlowQueue {
    fn at(&self, _: &MergeKey) -> Result<At, String> {
        Ok(At {
            base: "main".try_into().unwrap(),
            squash: false,
        })
    }

    fn merge_at(&self, _: &MergeKey, _: bool) -> Result<Merged, String> {
        Err("a merge was not asked".to_owned())
    }

    fn enqueue_at(&self, _: &MergeKey, _: bool) -> Result<Merged, String> {
        self.began.lock().unwrap().send(()).unwrap();
        // Bounded, so a red run whose test thread never lets it answer fails and never hangs.
        self.answer
            .lock()
            .unwrap()
            .recv_timeout(WAIT)
            .expect("the test lets the queue answer");
        Err("the queue refused it".to_owned())
    }
}

/// #9023: a press that is with the forge keeps its ask listed. A second press, made meanwhile,
/// says the first is being performed, and does not read as "not waiting any more"; once the
/// forge refuses, exactly one ask waits and the refusal is the first press's answer.
#[test]
fn a_press_with_the_forge_keeps_its_ask_and_a_second_press_is_told_so() {
    let (holds, key) = one_asked(LandAs::Enqueue);
    let (began_tx, began) = std::sync::mpsc::channel();
    let (answer, answer_rx) = std::sync::mpsc::channel();
    let forge = SlowQueue {
        began: std::sync::Mutex::new(began_tx),
        answer: std::sync::Mutex::new(answer_rx),
    };
    let the_window =
        || Answerer::admitted(crate::harness::asks::Admitted::LocalUi).expect("the window answers");
    let press = || holds.press(4, &key, Seen::None, the_window(), &forge);
    // What a second press, a listing and a Don't merge find while the first is with the forge,
    // taken before the forge is let answer, so a red run fails and never hangs.
    let (second, listed, withdrawn, first) = std::thread::scope(|scope| {
        let first = scope.spawn(press);
        began
            .recv_timeout(WAIT)
            .expect("the press reaches the forge");
        let second = press();
        let listed = holds.every();
        let withdrawn = holds.dont_merge(4, &key, the_window());
        answer.send(()).unwrap();
        (second, listed, withdrawn, first.join().unwrap())
    });
    assert_eq!(second, Err(NotMerged::BeingPerformed));
    assert_eq!(listed.len(), 1, "the ask is still listed");
    assert!(listed[0].performing);
    assert_eq!(
        withdrawn,
        Err(NotMerged::BeingPerformed),
        "a press with the forge cannot be withdrawn"
    );
    assert_eq!(
        first,
        Err(NotMerged::Forge("the queue refused it".to_owned()))
    );
    let every = holds.every();
    assert_eq!(every.len(), 1, "exactly one ask is held");
    assert!(!every[0].performing, "and it can be pressed again");
    assert!(every[0].asked);
}

/// Chat 4's one ask for request 7 of `o/r`, raised to `act` and asked about, so a press is made.
fn one_asked(act: LandAs) -> (Holds, MergeKey) {
    let key = MergeKey {
        repo: "o/r".try_into().unwrap(),
        number: 7,
        head: "0123456789abcdef0123456789abcdef01234567"
            .try_into()
            .unwrap(),
        base: "main".try_into().unwrap(),
    };
    let facts = Facts {
        title: "Add the parser".to_owned(),
        author: "octo".to_owned(),
        checks: crate::forge::checks::Checks {
            total: Some(1),
            ci: crate::forge::checks::Ci::Passed,
            why: None,
            failed: Vec::new(),
        },
        ruleset: Ruleset::None,
        approved_by: None,
        squash: false,
        read_at: 40,
    };
    let holds = Holds::default();
    assert_eq!(
        holds.raise_as(4, key.clone(), facts.clone(), act, 1_000),
        Raised::New
    );
    holds
        .refresh(4, &key, key.clone(), facts, Reread::AsksOnceMore)
        .unwrap();
    (holds, key)
}

/// A forge whose every call panics, as a bug in a backend would, counting the calls made of it.
#[derive(Default)]
struct Panics(std::sync::atomic::AtomicUsize);

impl MergeForge for Panics {
    fn at(&self, _: &MergeKey) -> Result<At, String> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        panic!("the backend failed");
    }

    fn merge_at(&self, _: &MergeKey, _: bool) -> Result<Merged, String> {
        panic!("the backend failed");
    }
}

/// A forge that reads the base as `main` and refuses every merge, counting the reads made of it.
#[derive(Default)]
struct Refuses(std::sync::atomic::AtomicUsize);

impl MergeForge for Refuses {
    fn at(&self, _: &MergeKey) -> Result<At, String> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(At {
            base: "main".try_into().unwrap(),
            squash: false,
        })
    }

    fn merge_at(&self, _: &MergeKey, _: bool) -> Result<Merged, String> {
        Err("the forge refused it".to_owned())
    }
}

/// #9023: a press whose forge call panics does not leave its ask marked as being performed for
/// ever. The ask waits as it was: a second press reaches the forge, and Don't merge takes it away.
#[test]
fn a_press_whose_forge_panics_leaves_its_ask_pressable_and_withdrawable() {
    let (holds, key) = one_asked(LandAs::Merge);
    let the_window =
        || Answerer::admitted(crate::harness::asks::Admitted::LocalUi).expect("the window answers");
    let panics = Panics::default();
    let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        holds.press(4, &key, Seen::None, the_window(), &panics)
    }));
    assert!(unwound.is_err(), "the forge panicked");
    assert_eq!(panics.0.load(std::sync::atomic::Ordering::SeqCst), 1);
    let every = holds.every();
    assert_eq!(every.len(), 1, "the ask still waits");
    assert!(!every[0].performing, "and is not left being performed");
    assert!(every[0].asked);

    let refuses = Refuses::default();
    assert_eq!(
        holds.press(4, &key, Seen::None, the_window(), &refuses),
        Err(NotMerged::Forge("the forge refused it".to_owned()))
    );
    assert_eq!(
        refuses.0.load(std::sync::atomic::Ordering::SeqCst),
        1,
        "a second press reaches the forge"
    );
    assert_eq!(
        holds.dont_merge(4, &key, the_window()),
        Ok(()),
        "Don't merge takes it away"
    );
    assert!(holds.every().is_empty());
}
