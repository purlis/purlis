// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::forge::proxy::ChatId;
use std::os::unix::fs::PermissionsExt as _;

const PROJECT: &str = "01JGFJJZ000000000000000000";

/// A token of GitHub's fine-grained shape, worth nothing: built here so no scanner reads one.
fn fine_grained(letter: char) -> String {
    format!("{}{}", "github_pat_", letter.to_string().repeat(82))
}

fn gitlab_access() -> String {
    format!("{}{}", "glpat-", "a".repeat(20))
}

fn given(token: &str) -> Given {
    Given {
        project: PROJECT.to_owned(),
        kind: "github".to_owned(),
        host: "github.com".to_owned(),
        token: Token::new(token.to_owned()),
        repos: vec![HostRepo {
            path: "acme/site".to_owned(),
            repo_id: 7,
            default_branch: "main".to_owned(),
            node_id: None,
        }],
    }
}

fn request(repo: &str, repo_id: Option<u64>) -> CredentialRequest {
    CredentialRequest {
        kind: proxy::Kind::GitHub,
        host: "github.com".to_owned(),
        port: 443,
        repo_id,
        chat: ChatId::new("a-run"),
        repo: repo.to_owned(),
    }
}

fn served(source: &HostCredentials, request: &CredentialRequest) -> Option<String> {
    source
        .credential_for(request)
        .ok()
        .map(|credential| credential.secret.expose().to_owned())
}

#[test]
fn a_given_credential_is_served_for_its_repo_and_kept_where_only_this_user_reads_it() {
    let config = tempfile::tempdir().unwrap();
    set(config.path(), given(&fine_grained('a'))).unwrap();
    let source = HostCredentials::new(config.path(), PROJECT);
    assert_eq!(
        served(&source, &request("acme/site", Some(7))),
        Some(fine_grained('a'))
    );
    let kept = path(config.path());
    let mode = std::fs::metadata(kept).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    let folder = path(config.path()).parent().unwrap().to_path_buf();
    let mode = std::fs::metadata(folder).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
}

#[test]
fn a_credential_is_served_for_no_other_repo_id_host_port_or_project() {
    let config = tempfile::tempdir().unwrap();
    set(config.path(), given(&fine_grained('a'))).unwrap();
    let source = HostCredentials::new(config.path(), PROJECT);
    assert_eq!(served(&source, &request("acme/other", Some(8))), None);
    assert_eq!(
        served(&source, &request("acme/site", Some(8))),
        None,
        "another repo renamed into the path"
    );
    assert_eq!(
        served(&source, &request("acme/other", Some(7))),
        None,
        "the id under another path"
    );
    assert_eq!(
        served(&source, &request("acme/site", None)),
        None,
        "a repo with no id the forge gave"
    );
    let mut elsewhere = request("acme/site", Some(7));
    elsewhere.host = "github.example".to_owned();
    assert_eq!(served(&source, &elsewhere), None);
    let mut port = request("acme/site", Some(7));
    port.port = 8443;
    assert_eq!(served(&source, &port), None);
    let other = HostCredentials::new(config.path(), "01JGFJJZ000000000000000001");
    assert_eq!(served(&other, &request("acme/site", Some(7))), None);
}

#[test]
fn a_revoked_credential_stops_the_next_request_of_a_source_already_made() {
    let config = tempfile::tempdir().unwrap();
    set(config.path(), given(&fine_grained('a'))).unwrap();
    let source = HostCredentials::new(config.path(), PROJECT);
    let push = request("acme/site", Some(7));
    assert!(served(&source, &push).is_some());
    assert!(revoke(config.path(), PROJECT, Some("github.com")).unwrap());
    assert_eq!(served(&source, &push), None);
    let said = source.none_said(&push).unwrap();
    assert!(said.contains("Nothing was sent"), "{said}");
    assert!(!revoke(config.path(), PROJECT, None).unwrap(), "none left");
}

#[test]
fn a_credential_given_again_replaces_the_one_before_it() {
    let config = tempfile::tempdir().unwrap();
    set(config.path(), given(&fine_grained('a'))).unwrap();
    set(config.path(), given(&fine_grained('b'))).unwrap();
    assert_eq!(status(config.path()).unwrap().len(), 1);
    let source = HostCredentials::new(config.path(), PROJECT);
    assert_eq!(
        served(&source, &request("acme/site", Some(7))),
        Some(fine_grained('b'))
    );
}

#[test]
fn revoking_one_forge_host_leaves_the_projects_other_and_another_projects() {
    let config = tempfile::tempdir().unwrap();
    set(config.path(), given(&fine_grained('a'))).unwrap();
    let mut gitlab = given(&gitlab_access());
    gitlab.kind = "gitlab".to_owned();
    gitlab.host = "gitlab.com".to_owned();
    set(config.path(), gitlab).unwrap();
    let mut other = given(&fine_grained('c'));
    other.project = "01JGFJJZ000000000000000001".to_owned();
    set(config.path(), other).unwrap();
    assert!(revoke(config.path(), PROJECT, Some("github.com")).unwrap());
    let left: Vec<(String, String)> = status(config.path())
        .unwrap()
        .into_iter()
        .map(|held| (held.project, held.host))
        .collect();
    assert_eq!(
        left,
        [
            (PROJECT.to_owned(), "gitlab.com".to_owned()),
            (
                "01JGFJJZ000000000000000001".to_owned(),
                "github.com".to_owned()
            ),
        ]
    );
}

#[test]
fn a_token_its_owner_did_not_narrow_is_refused_and_nothing_is_kept() {
    let config = tempfile::tempdir().unwrap();
    for prefix in ["ghp_", "gho_", "ghu_", "ghs_", "ghr_", "glcbt-", ""] {
        let token = format!("{prefix}{}", "a".repeat(40));
        let why = set(config.path(), given(&token)).unwrap_err();
        assert!(!why.contains(&token), "the token is said");
    }
    assert!(set(config.path(), given(&gitlab_access())).is_err());
    assert!(!path(config.path()).exists());
}

#[test]
fn a_credential_with_no_repo_an_unusable_one_or_no_forge_id_is_refused() {
    let config = tempfile::tempdir().unwrap();
    let with = |repos: Vec<HostRepo>| Given {
        repos,
        ..given(&fine_grained('a'))
    };
    let repo = |path: &str, repo_id| HostRepo {
        path: path.to_owned(),
        repo_id,
        default_branch: "main".to_owned(),
        node_id: None,
    };
    let branchless = HostRepo {
        default_branch: String::new(),
        ..repo("acme/site", 7)
    };
    for repos in [
        vec![],
        vec![repo("acme", 7)],
        vec![repo("Acme/Site", 7)],
        vec![repo("acme/site", 0)],
        vec![branchless],
        vec![repo("acme/site", 7), repo("acme/site", 8)],
    ] {
        assert!(set(config.path(), with(repos)).is_err());
    }
}

#[test]
fn a_forge_host_has_one_spelling_so_a_revoke_leaves_no_twin() {
    let config = tempfile::tempdir().unwrap();
    for host in ["github.com:443", "GitHub.com", "github.com:0443"] {
        let mut twin = given(&fine_grained('a'));
        twin.host = host.to_owned();
        assert!(set(config.path(), twin).is_err(), "{host}");
    }
    let mut ported = given(&fine_grained('a'));
    ported.host = "github.example:8443".to_owned();
    set(config.path(), ported).unwrap();
}

#[test]
fn a_file_that_cannot_be_trusted_serves_nothing_is_not_written_over_and_is_removed_by_a_revoke() {
    let config = tempfile::tempdir().unwrap();
    set(config.path(), given(&fine_grained('a'))).unwrap();
    let kept = path(config.path());
    std::fs::set_permissions(&kept, std::fs::Permissions::from_mode(0o644)).unwrap();
    let source = HostCredentials::new(config.path(), PROJECT);
    let push = request("acme/site", Some(7));
    assert_eq!(served(&source, &push), None);
    assert!(set(config.path(), given(&fine_grained('b'))).is_err());
    assert!(revoke(config.path(), PROJECT, None).unwrap());
    assert!(!kept.exists());
}

#[test]
fn a_revoke_removes_what_a_write_that_never_ended_left() {
    let config = tempfile::tempdir().unwrap();
    set(config.path(), given(&fine_grained('a'))).unwrap();
    let left = path(config.path()).with_file_name(format!(".{FILE}.1.0.part"));
    std::fs::write(&left, fine_grained('a')).unwrap();
    assert!(revoke(config.path(), PROJECT, None).unwrap());
    assert!(!left.exists());
}

#[test]
fn nothing_said_of_a_credential_holds_its_token() {
    let config = tempfile::tempdir().unwrap();
    let token = fine_grained('a');
    assert!(!format!("{:?}", given(&token)).contains(&token));
    set(config.path(), given(&token)).unwrap();
    let said = serde_json::to_string(&status(config.path()).unwrap()).unwrap();
    assert!(!said.contains("github_pat_"), "{said}");
    // A file cut short is refused in words that quote none of it.
    let kept = path(config.path());
    let text = std::fs::read_to_string(&kept).unwrap();
    std::fs::write(&kept, &text[..text.len() - 3]).unwrap();
    let why = status(config.path()).unwrap_err();
    assert!(!why.contains("github_pat_"), "{why}");
}

fn ask(config: &std::path::Path, ask: &Ask) -> Result<Vec<Status>, String> {
    let line = serde_json::to_string(ask).unwrap();
    asked(config, &line).map(|said| serde_json::from_str(&said).unwrap())
}

#[test]
fn the_desktop_gives_reads_and_revokes_a_credential_by_one_line_and_is_never_told_the_token() {
    let config = tempfile::tempdir().unwrap();
    let project = || PROJECT.to_owned();
    let given = given(&fine_grained('a'));
    let line = serde_json::to_string(&Ask::Set { given }).unwrap();
    let said = asked(config.path(), &line).unwrap();
    assert!(said.contains("acme/site"), "{said}");
    assert!(!said.contains("github_pat_"), "{said}");
    let held = ask(config.path(), &Ask::Status { project: project() }).unwrap();
    assert_eq!(held.len(), 1);
    let revoke = Ask::Revoke {
        project: project(),
        host: Some("github.com".to_owned()),
    };
    assert_eq!(ask(config.path(), &revoke).unwrap(), []);
}

#[test]
fn a_line_that_does_not_read_is_refused_in_words_that_quote_none_of_it() {
    let config = tempfile::tempdir().unwrap();
    let line = format!("{{\"ask\":\"set\",\"given\":\"{}\"}}", fine_grained('a'));
    let why = asked(config.path(), &line).unwrap_err();
    assert!(!why.contains("github_pat_"), "{why}");
}

#[test]
fn a_desktop_that_lets_the_host_go_leaves_no_credential_there() {
    let config = tempfile::tempdir().unwrap();
    set(config.path(), given(&fine_grained('a'))).unwrap();
    ask(config.path(), &Ask::RevokeAll).unwrap();
    assert!(!path(config.path()).exists());
    ask(config.path(), &Ask::RevokeAll).unwrap();
}

fn reads(config: &Path) -> Result<InUse, String> {
    leave_to_read(config, PROJECT, "github.com", 7)()
}

fn soon(what: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !what() {
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    true
}

#[test]
fn git_reads_only_while_the_very_token_it_started_with_is_held() {
    crate::unsteered!();
    let config = tempfile::tempdir().unwrap();
    assert!(reads(config.path()).is_err(), "none is held");

    set(config.path(), given(&fine_grained('a'))).unwrap();
    let reading = reads(config.path()).unwrap();
    set(config.path(), given(&fine_grained('a'))).unwrap();
    std::thread::sleep(LOOKS * 3);
    assert!(!reading.called_off.load(Ordering::Acquire), "the same one");

    set(config.path(), given(&fine_grained('b'))).unwrap();
    assert!(soon(|| reading.called_off.load(Ordering::Acquire)));

    let reading = reads(config.path()).unwrap();
    revoke(config.path(), PROJECT, None).unwrap();
    assert!(soon(|| reading.called_off.load(Ordering::Acquire)));
}

/// What git has read, and its token, are in its memory, which such a program may look into.
#[test]
fn a_program_that_could_read_the_tokens_starts_only_once_no_git_reads_with_one() {
    crate::unsteered!();
    let config = tempfile::tempdir().unwrap();
    set(config.path(), given(&fine_grained('a'))).unwrap();
    let starts =
        || forgotten_unless_held(Some(config.path()), ProgramKind::Harness, &RunSandbox::Off);

    let reading = reads(config.path()).unwrap();
    let why = starts().unwrap_err();
    assert!(why.contains("not started"), "{why}");
    assert_eq!(status(config.path()).unwrap(), [], "the token is gone");
    assert!(reads(config.path()).is_err(), "no other starts to read");

    // As a git that is ended does.
    let ended = Arc::new(AtomicBool::new(false));
    let ends = ended.clone();
    std::thread::spawn(move || {
        soon(|| reading.called_off.load(Ordering::Acquire));
        ends.store(true, Ordering::Release);
        drop(reading);
    });
    starts().unwrap();
    assert!(ended.load(Ordering::Acquire), "a read was still under way");
}
