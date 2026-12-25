// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The held-act adapters, each against a fake forge: no network. The fake records every call so a
//! test reads exactly what was sent, and which credential sent it.

use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use super::*;
use crate::forge::transport::{Endpoint, NoAnswer};

/// Every call a fake saw: who sent it, the method, the path and the call.
type Seen = Arc<Mutex<Vec<(String, String, String, Call)>>>;

type Handler = dyn Fn(&str, &str, &Call) -> Option<(u16, Value)> + Send + Sync;

/// A forge that answers from a function of (method, path) and records what it was sent.
struct Fake {
    who: &'static str,
    answer: Box<Handler>,
    seen: Seen,
}

impl Transport for Fake {
    fn send(&self, _: &Forge, call: &Call) -> Result<Reply, NoAnswer> {
        let (method, path) = match &call.endpoint {
            Endpoint::Rest { method, path } => (method.map_or("GET", Method::word), path.clone()),
            Endpoint::Graphql => ("POST", "graphql".to_owned()),
        };
        self.seen.lock().unwrap().push((
            self.who.to_owned(),
            method.to_owned(),
            path.clone(),
            call.clone(),
        ));
        let (status, body) =
            (self.answer)(method, &path, call).unwrap_or((404, json!({"message": "Not Found"})));
        // Status 0 stands for a call the forge never answered in time.
        if status == 0 {
            return Err(NoAnswer::Timeout(
                "the forge did not answer in time".to_owned(),
            ));
        }
        // Status 1 stands for a call that got no HTTP answer at all, failing the way the
        // production transport fails (`Http::send`): a timeout, a reset, a DNS or TLS error,
        // all as `NoAnswer::Missing` with the transport's words.
        if status == 1 {
            return Err(NoAnswer::Missing(format!(
                "{method} https://api.github.com failed: io: Connection reset by peer (os error 54)"
            )));
        }
        let ok = status < 400;
        Ok(Reply {
            code: i32::from(!ok),
            out: if ok { body.to_string() } else { String::new() },
            err: if ok {
                String::new()
            } else {
                format!("{body} (HTTP {status})")
            },
            status: Some(status),
            headers: Vec::new(),
        })
    }

    fn check_auth(&self, _: &Forge) -> Result<(), ForgeError> {
        Ok(())
    }
}

struct Files(Vec<TipChange>);

impl TipFiles for Files {
    fn changes(&self, _: &HeadSha, _: &HeadSha) -> Result<Vec<TipChange>, String> {
        Ok(self.0.clone())
    }
    fn message(&self, _: &HeadSha) -> Result<String, String> {
        Ok("Pin the runner".to_owned())
    }
}

struct Second {
    answer: Arc<Handler>,
    seen: Seen,
    used: Arc<Mutex<Vec<String>>>,
}

impl WorkflowTransports for Second {
    fn with(&self, _: &Forge, secret: &Secret) -> Result<Arc<dyn Transport>, String> {
        self.used.lock().unwrap().push(secret.expose().to_owned());
        let answer = self.answer.clone();
        Ok(Arc::new(Fake {
            who: "workflow",
            answer: Box::new(move |m, p, c| answer(m, p, c)),
            seen: self.seen.clone(),
        }))
    }
}

fn sha(c: char) -> HeadSha {
    HeadSha::try_from(c.to_string().repeat(40)).unwrap()
}
fn repo(path: &str) -> Repo {
    Repo::try_from(path).unwrap()
}
fn tag(name: &str) -> TagName {
    TagName::try_from(name.to_owned()).unwrap()
}
fn field(call: &Call, name: &str) -> Option<String> {
    call.fields.iter().find_map(|f| match f {
        Field::Text(n, v) | Field::Typed(n, v) if n == name => Some(v.clone()),
        _ => None,
    })
}
fn all(call: &Call, name: &str) -> Vec<String> {
    call.fields
        .iter()
        .filter_map(|f| match f {
            Field::Text(n, v) | Field::Typed(n, v) if n == name => Some(v.clone()),
            _ => None,
        })
        .collect()
}

fn build(
    kind: Kind,
    answer: impl Fn(&str, &str, &Call) -> Option<(u16, Value)> + Send + Sync + 'static,
    files: Vec<TipChange>,
) -> (Box<dyn HeldForge>, Seen, Arc<Mutex<Vec<String>>>) {
    build_reading(kind, answer, Arc::new(Files(files)))
}

/// [`build`], with the push's files read from `files`.
fn build_reading(
    kind: Kind,
    answer: impl Fn(&str, &str, &Call) -> Option<(u16, Value)> + Send + Sync + 'static,
    files: Arc<dyn TipFiles>,
) -> (Box<dyn HeldForge>, Seen, Arc<Mutex<Vec<String>>>) {
    let answer: Arc<Handler> = Arc::new(answer);
    let seen: Seen = Arc::default();
    let used = Arc::new(Mutex::new(Vec::new()));
    let person = Fake {
        who: "person",
        answer: Box::new({
            let answer = answer.clone();
            move |m, p, c| answer(m, p, c)
        }),
        seen: seen.clone(),
    };
    let forge = Forge {
        kind,
        host: match kind {
            Kind::GitHub => "github.com".to_owned(),
            Kind::GitLab => "gitlab.com".to_owned(),
        },
    };
    let held = held_forge(
        forge,
        Arc::new(person),
        files,
        Arc::new(Second {
            answer,
            seen: seen.clone(),
            used: used.clone(),
        }),
        Some("7".to_owned()),
    );
    (held, seen, used)
}

fn calls(seen: &Seen) -> Vec<(String, String, String)> {
    seen.lock()
        .unwrap()
        .iter()
        .map(|(who, m, p, _)| (who.clone(), m.clone(), p.clone()))
        .collect()
}

fn workflow_file() -> Vec<TipChange> {
    vec![
        TipChange {
            path: ".github/workflows/ci.yml".into(),
            content: Some("on: push\n".into()),
            executable: false,
            added: false,
        },
        TipChange {
            path: "old.txt".into(),
            content: None,
            executable: false,
            added: false,
        },
    ]
}

// GitHub ----------------------------------------------------------------------------------

fn github_reads(method: &str, path: &str, _: &Call) -> Option<(u16, Value)> {
    match (method, path) {
        ("GET", "repos/acme/app") => Some((
            200,
            json!({"default_branch": "main", "id": 4242, "allow_forking": true}),
        )),
        ("GET", "repos/acme/app/git/ref/heads/main") => Some((
            200,
            json!({"object": {"type": "commit", "sha": sha('1').as_str()}}),
        )),
        ("GET", "repos/acme/app/git/ref/tags/v1") => Some((
            200,
            json!({"object": {"type": "tag", "sha": sha('7').as_str()}}),
        )),
        ("GET", p) if p == format!("repos/acme/app/git/tags/{}", sha('7').as_str()) => Some((
            200,
            json!({"object": {"type": "commit", "sha": sha('3').as_str()}}),
        )),
        ("GET", "repos/acme/app/commits/feature") => Some((200, json!({"sha": sha('2').as_str()}))),
        ("GET", p) if p.starts_with("repos/acme/app/compare/") => {
            let ahead = p.contains(sha('1').as_str());
            Some((
                200,
                json!({"status": if ahead { "ahead" } else { "diverged" }}),
            ))
        }
        ("GET", "user") => Some((200, json!({"login": "ada"}))),
        _ => None,
    }
}

#[test]
fn github_reads_say_what_an_ask_shows() {
    let (forge, _, _) = build(Kind::GitHub, github_reads, vec![]);
    let app = repo("acme/app");
    assert_eq!(forge.rev_commit(&app, "feature").unwrap(), sha('2'));
    let (base, tip) = forge.default_branch(&app).unwrap();
    assert_eq!((base.as_str(), tip), ("main", sha('1')));
    assert_eq!(
        forge
            .branch_tip(&app, &Base::try_from("nope").unwrap())
            .unwrap(),
        None
    );
    assert!(
        forge
            .on_branch(&app, &Base::try_from("main").unwrap(), &sha('1'))
            .unwrap()
    );
    assert!(
        !forge
            .on_branch(&app, &Base::try_from("main").unwrap(), &sha('2'))
            .unwrap()
    );
    assert_eq!(forge.source_id(&app).unwrap(), "4242");
    assert_eq!(forge.account().unwrap(), "ada");
    assert!(forge.may_fork(&app).unwrap());
    assert_eq!(forge.ci_config_path(&app).unwrap(), None);
}

#[test]
fn github_follows_an_annotated_tag_to_its_commit_and_finds_none_for_a_missing_one() {
    let (forge, _, _) = build(Kind::GitHub, github_reads, vec![]);
    let app = repo("acme/app");
    assert_eq!(forge.tag_at(&app, &tag("v1")).unwrap(), Some(sha('3')));
    assert_eq!(forge.tag_at(&app, &tag("v2")).unwrap(), None);
}

#[test]
fn github_makes_a_tag_as_a_ref_at_the_commit_and_nothing_else() {
    let (forge, seen, _) = build(Kind::GitHub, |_, _, _| Some((201, json!({}))), vec![]);
    forge
        .create_tag(&repo("acme/app"), &tag("v1"), &sha('2'))
        .unwrap();
    let log = seen.lock().unwrap();
    assert_eq!(log.len(), 1);
    let (who, method, path, call) = &log[0];
    assert_eq!(
        (who.as_str(), method.as_str(), path.as_str()),
        ("person", "POST", "repos/acme/app/git/refs")
    );
    assert_eq!(field(call, "ref").as_deref(), Some("refs/tags/v1"));
    assert_eq!(field(call, "sha").as_deref(), Some(sha('2').as_str()));
}

#[test]
fn github_never_moves_a_tag_that_exists_the_forge_refuses_and_the_words_come_back() {
    let (forge, _, _) = build(
        Kind::GitHub,
        |_, _, _| Some((422, json!({"message": "Reference already exists"}))),
        vec![],
    );
    let said = forge
        .create_tag(&repo("acme/app"), &tag("v1"), &sha('2'))
        .unwrap_err();
    assert!(said.contains("Reference already exists"), "{said}");
}

#[test]
fn github_makes_the_release_against_the_tag_with_no_target_commitish() {
    let (forge, seen, _) = build(Kind::GitHub, |_, _, _| Some((201, json!({}))), vec![]);
    forge
        .create_release(&repo("acme/app"), &tag("v1"), "One", "Notes", false, true)
        .unwrap();
    let log = seen.lock().unwrap();
    let (_, method, path, call) = &log[0];
    assert_eq!(
        (method.as_str(), path.as_str()),
        ("POST", "repos/acme/app/releases")
    );
    assert_eq!(field(call, "tag_name").as_deref(), Some("v1"));
    assert_eq!(field(call, "body").as_deref(), Some("Notes"));
    assert_eq!(field(call, "prerelease").as_deref(), Some("true"));
    assert_eq!(field(call, "target_commitish"), None);
}

#[test]
fn github_forks_into_the_persons_account_with_no_organization_named() {
    let (forge, seen, _) = build(
        Kind::GitHub,
        |method, _, _| match method {
            "GET" => Some((200, json!({"id": 4242}))),
            _ => Some((202, json!({"full_name": "ada/app", "id": 77}))),
        },
        vec![],
    );
    let made = forge.make_fork(&repo("acme/app"), "4242").unwrap();
    assert_eq!((made.path.as_str(), made.id.as_str()), ("ada/app", "77"));
    let log = seen.lock().unwrap();
    let fork = log.last().unwrap();
    assert!(fork.3.fields.is_empty(), "{:?}", fork.3.fields);
    assert_eq!(fork.2, "repos/acme/app/forks");
}

fn github_push_forge(branch_exists: bool) -> (Box<dyn HeldForge>, Seen, Arc<Mutex<Vec<String>>>) {
    build(
        Kind::GitHub,
        move |method, path, _| match (method, path) {
            ("GET", "repos/acme/app") => Some((200, json!({"default_branch": "main"}))),
            ("GET", "repos/acme/app/git/ref/heads/ci") if branch_exists => Some((
                200,
                json!({"object": {"type": "commit", "sha": sha('1').as_str()}}),
            )),
            ("GET", "repos/acme/app/git/ref/heads/main") => Some((
                200,
                json!({"object": {"type": "commit", "sha": sha('1').as_str()}}),
            )),
            ("GET", p) if p == format!("repos/acme/app/git/commits/{}", sha('1').as_str()) => {
                Some((200, json!({"tree": {"sha": "t0"}})))
            }
            ("POST", "repos/acme/app/git/blobs") => Some((201, json!({"sha": "b1"}))),
            ("POST", "repos/acme/app/git/trees") => Some((201, json!({"sha": "t1"}))),
            ("POST", "repos/acme/app/git/commits") => {
                Some((201, json!({"sha": sha('c').as_str()})))
            }
            ("PATCH", p) if branch_exists && p == "repos/acme/app/git/refs/heads/ci" => {
                Some((200, json!({})))
            }
            ("POST", "repos/acme/app/git/refs") if !branch_exists => Some((201, json!({}))),
            _ => None,
        },
        workflow_file(),
    )
}

#[test]
fn github_pushes_one_commit_on_the_base_with_the_second_credential_and_a_lease() {
    let (forge, seen, used) = github_push_forge(true);
    let secret = Secret::new("wf-token".to_owned());
    forge
        .push_tip(
            &repo("acme/app"),
            &Base::try_from("ci").unwrap(),
            &sha('9'),
            &sha('1'),
            false,
            Some(&secret),
        )
        .unwrap();
    assert_eq!(used.lock().unwrap().as_slice(), ["wf-token"]);
    let log = seen.lock().unwrap();
    // Every call of the push is the second credential's, and none is the everyday sign-in's.
    assert!(
        log.iter().all(|(who, ..)| who == "workflow"),
        "{:?}",
        calls(&seen)
    );
    let tree = log
        .iter()
        .find(|(_, _, p, _)| p.ends_with("git/trees"))
        .unwrap();
    assert_eq!(field(&tree.3, "base_tree").as_deref(), Some("t0"));
    assert_eq!(
        all(&tree.3, "tree[][path]"),
        [".github/workflows/ci.yml", "old.txt"]
    );
    assert_eq!(all(&tree.3, "tree[][sha]"), ["b1", "null"]);
    let commit = log
        .iter()
        .find(|(_, _, p, _)| p.ends_with("git/commits") && p.starts_with("repos"))
        .unwrap();
    assert_eq!(all(&commit.3, "parents[]"), [sha('1').as_str()]);
    assert_eq!(
        field(&commit.3, "message").as_deref(),
        Some("Pin the runner")
    );
    let moved = log.last().unwrap();
    assert_eq!(
        (moved.1.as_str(), moved.2.as_str()),
        ("PATCH", "repos/acme/app/git/refs/heads/ci")
    );
    assert_eq!(field(&moved.3, "force").as_deref(), Some("false"));
}

#[test]
fn github_makes_a_branch_that_was_not_there_by_creating_the_ref_not_moving_one() {
    let (forge, seen, _) = github_push_forge(false);
    let secret = Secret::new("wf".to_owned());
    forge
        .push_tip(
            &repo("acme/app"),
            &Base::try_from("ci").unwrap(),
            &sha('9'),
            &sha('1'),
            true,
            Some(&secret),
        )
        .unwrap();
    let log = seen.lock().unwrap();
    let last = log.last().unwrap();
    assert_eq!(
        (last.1.as_str(), last.2.as_str()),
        ("POST", "repos/acme/app/git/refs")
    );
    assert_eq!(field(&last.3, "ref").as_deref(), Some("refs/heads/ci"));
    // The base is the default branch's tip, read at the push.
    let commit = log
        .iter()
        .find(|(_, _, p, _)| p.ends_with("git/commits") && p.starts_with("repos"))
        .unwrap();
    assert_eq!(all(&commit.3, "parents[]"), [sha('1').as_str()]);
}

#[test]
fn github_refuses_a_branch_that_moved_and_says_the_forges_words() {
    let (forge, _, _) = build(
        Kind::GitHub,
        |method, path, _| match (method, path) {
            ("GET", "repos/acme/app/git/ref/heads/ci") => Some((
                200,
                json!({"object": {"type": "commit", "sha": sha('1').as_str()}}),
            )),
            ("GET", p) if p.contains("git/commits/") => Some((200, json!({"tree": {"sha": "t0"}}))),
            ("POST", "repos/acme/app/git/blobs") => Some((201, json!({"sha": "b1"}))),
            ("POST", "repos/acme/app/git/trees") => Some((201, json!({"sha": "t1"}))),
            ("POST", "repos/acme/app/git/commits") => {
                Some((201, json!({"sha": sha('c').as_str()})))
            }
            ("PATCH", _) => Some((422, json!({"message": "Update is not a fast forward"}))),
            _ => None,
        },
        workflow_file(),
    );
    let secret = Secret::new("wf".to_owned());
    let said = forge
        .push_tip(
            &repo("acme/app"),
            &Base::try_from("ci").unwrap(),
            &sha('9'),
            &sha('1'),
            false,
            Some(&secret),
        )
        .unwrap_err()
        .to_string();
    assert!(said.contains("not a fast forward"), "{said}");
}

#[test]
fn github_says_the_second_sign_in_is_refused_when_the_forge_answers_401_to_it() {
    // A dead token: GitHub answers 401 to the very first read the push makes.
    let (forge, seen, _) = build(
        Kind::GitHub,
        |_, _, _| Some((401, json!({"message": "Bad credentials"}))),
        workflow_file(),
    );
    let secret = Secret::new("dead".to_owned());
    let said = forge
        .push_tip(
            &repo("acme/app"),
            &Base::try_from("ci").unwrap(),
            &sha('9'),
            &sha('1'),
            false,
            Some(&secret),
        )
        .unwrap_err();
    let PushError::SecondSignInRefused(words) = said else {
        panic!("a 401 on the second token must be said as refused, got {said:?}");
    };
    assert!(words.contains("Bad credentials"), "{words}");
    // Nothing past the first refused read was sent.
    assert_eq!(seen.lock().unwrap().len(), 1);
}

#[test]
fn github_does_not_call_a_refusal_that_is_not_a_401_a_dead_second_sign_in() {
    let (forge, ..) = build(
        Kind::GitHub,
        |_, _, _| Some((403, json!({"message": "Resource not accessible"}))),
        workflow_file(),
    );
    let secret = Secret::new("alive".to_owned());
    let said = forge
        .push_tip(
            &repo("acme/app"),
            &Base::try_from("ci").unwrap(),
            &sha('9'),
            &sha('1'),
            false,
            Some(&secret),
        )
        .unwrap_err();
    assert!(matches!(said, PushError::Failed(_)), "{said:?}");
}

#[test]
fn github_pushes_nothing_without_the_second_credential() {
    let (forge, seen, _) = github_push_forge(true);
    let said = forge
        .push_tip(
            &repo("acme/app"),
            &Base::try_from("ci").unwrap(),
            &sha('9'),
            &sha('1'),
            false,
            None,
        )
        .unwrap_err()
        .to_string();
    assert!(said.contains("second sign-in"), "{said}");
    assert!(seen.lock().unwrap().is_empty());
}

// GitLab ----------------------------------------------------------------------------------

fn gitlab_reads(method: &str, path: &str, _: &Call) -> Option<(u16, Value)> {
    match (method, path) {
        ("GET", "projects/acme%2Fapp") => Some((
            200,
            json!({"default_branch": "main", "id": 9, "ci_config_path": "ci/pipeline.yml",
                   "forking_access_level": "enabled",
                   "namespace": {"id": 5, "kind": "user", "full_path": "acme"}}),
        )),
        ("GET", "projects/acme%2Fapp/repository/branches/main") => {
            Some((200, json!({"commit": {"id": sha('1').as_str()}})))
        }
        ("GET", "projects/acme%2Fapp/repository/tags/v1") => {
            Some((200, json!({"commit": {"id": sha('3').as_str()}})))
        }
        ("GET", p) if p.starts_with("projects/acme%2Fapp/repository/merge_base") => {
            // The merge base of a commit with main is the commit only where main has it.
            let id = if p.contains(sha('1').as_str()) {
                sha('1')
            } else {
                sha('0')
            };
            Some((200, json!({"id": id.as_str()})))
        }
        ("GET", "projects/acme%2Fapp/repository/commits/feature") => {
            Some((200, json!({"id": sha('2').as_str()})))
        }
        ("GET", "user") => Some((200, json!({"username": "ada"}))),
        _ => None,
    }
}

#[test]
fn gitlab_reads_say_what_an_ask_shows() {
    let (forge, _, _) = build(Kind::GitLab, gitlab_reads, vec![]);
    let app = repo("acme/app");
    assert_eq!(forge.rev_commit(&app, "feature").unwrap(), sha('2'));
    let (base, tip) = forge.default_branch(&app).unwrap();
    assert_eq!((base.as_str(), tip), ("main", sha('1')));
    assert_eq!(forge.tag_at(&app, &tag("v1")).unwrap(), Some(sha('3')));
    assert_eq!(forge.tag_at(&app, &tag("v2")).unwrap(), None);
    assert!(
        forge
            .on_branch(&app, &Base::try_from("main").unwrap(), &sha('1'))
            .unwrap()
    );
    assert!(
        !forge
            .on_branch(&app, &Base::try_from("main").unwrap(), &sha('2'))
            .unwrap()
    );
    assert_eq!(
        forge.ci_config_path(&app).unwrap().as_deref(),
        Some("ci/pipeline.yml")
    );
    assert_eq!(forge.source_id(&app).unwrap(), "9");
    assert_eq!(forge.account().unwrap(), "ada");
    assert!(forge.may_fork(&app).unwrap());
}

// Which protected branches vouch (#8715, #8728) -------------------------------------------

/// A GitHub repository whose branches are protected in every way a vouch must tell apart:
/// `m75-policy` by rulesets that require a pull request and restrict creations, `phase-1` by
/// rulesets that restrict updates and creations, `pr-only` by a ruleset that requires a pull
/// request but lets the branch be made, `stable` by classic protection that requires reviews,
/// `frozen` by classic protection that restricts who pushes and blocks creations, `pushers` by
/// classic protection that restricts who pushes but not who makes the branch, `release/x` by a `release/*` (or `~ALL`) ruleset that stops no push,
/// `main` against deletion alone, `classic-checks` by classic protection that only requires a
/// check, and `unread` by rules the forge would not show.
///
/// The rulesets themselves (#8735): 7 names its branches exactly, and 13 is an organization's
/// that names `phase-1`. These require a pull request and restrict creations, but not by the
/// branch's own name: `glob/x` by a `glob/*` ruleset, `everything` by a `~ALL` one, `half` for
/// its creations alone. `excluded` is named by a ruleset that also excludes it, `unshown`'s
/// ruleset the forge would not show, `blind`'s it shows without conditions, and `anonymous`'s
/// rules name no ruleset.
fn github_protection(method: &str, path: &str, call: &Call) -> Option<(u16, Value)> {
    let branch = |name: &str, c: char| -> Value {
        json!({"name": name, "protected": true, "commit": {"sha": sha(c).as_str()}})
    };
    let of = |id: u64, types: &[&str]| -> Vec<Value> {
        types
            .iter()
            .map(|kind| json!({"type": kind, "ruleset_id": id}))
            .collect()
    };
    let rules = |types: &[&str]| Value::from(of(7, types));
    let held_by = |id: u64| Some((200, Value::from(of(id, &["pull_request", "creation"]))));
    let ruleset = |include: &[&str], exclude: &[&str]| {
        Some((
            200,
            json!({"conditions": {"ref_name": {"include": include, "exclude": exclude}}}),
        ))
    };
    let no_classic = Some((404, json!({"message": "Branch not protected"})));
    match (method, path) {
        ("GET", "repos/acme/app/branches?protected=true&per_page=100") => Some((
            200,
            json!([
                branch("main", '1'),
                branch("m75-policy", '5'),
                branch("phase-1", '6'),
                branch("stable", '8'),
                branch("frozen", '9'),
                branch("pr-only", 'd'),
                branch("pushers", 'e'),
                branch("release/x", 'a'),
                branch("classic-checks", 'b'),
                branch("unread", 'c'),
                branch("glob/x", 'f'),
                branch("everything", '2'),
                branch("half", '3'),
                branch("excluded", '4'),
                branch("unshown", '0'),
                branch("blind", '7'),
            ]),
        )),
        ("GET", "repos/acme/app/rules/branches/main?per_page=100") => {
            Some((200, rules(&["deletion"])))
        }
        ("GET", "repos/acme/app/rules/branches/m75-policy?per_page=100") => {
            Some((200, rules(&["deletion", "pull_request", "creation"])))
        }
        ("GET", "repos/acme/app/rules/branches/phase-1?per_page=100") => {
            Some((200, Value::from(of(13, &["update", "creation"]))))
        }
        ("GET", "repos/acme/app/rules/branches/glob/x?per_page=100") => held_by(8),
        ("GET", "repos/acme/app/rules/branches/everything?per_page=100") => held_by(9),
        ("GET", "repos/acme/app/rules/branches/half?per_page=100") => Some((
            200,
            Value::from([of(7, &["pull_request"]), of(9, &["creation"])].concat()),
        )),
        ("GET", "repos/acme/app/rules/branches/excluded?per_page=100") => held_by(10),
        ("GET", "repos/acme/app/rules/branches/unshown?per_page=100") => held_by(11),
        ("GET", "repos/acme/app/rules/branches/blind?per_page=100") => held_by(12),
        ("GET", "repos/acme/app/rulesets/7") => ruleset(
            &[
                "refs/heads/main",
                "refs/heads/m75-policy",
                "refs/heads/pr-only",
                "refs/heads/half",
            ],
            &[],
        ),
        // Neither a pattern, a bare name nor a longer name is the branch's own.
        ("GET", "repos/acme/app/rulesets/8") => ruleset(
            &["refs/heads/glob/*", "glob/x", "refs/heads/glob/x-old"],
            &[],
        ),
        ("GET", "repos/acme/app/rulesets/9") => ruleset(&["~ALL"], &[]),
        ("GET", "repos/acme/app/rulesets/10") => {
            ruleset(&["refs/heads/excluded"], &["refs/heads/excluded"])
        }
        ("GET", "repos/acme/app/rulesets/12") => Some((200, json!({"id": 12}))),
        ("GET", "repos/acme/app/rulesets/13") => ruleset(&["refs/heads/phase-1"], &[]),
        ("GET", "repos/acme/app/rules/branches/pr-only?per_page=100") => {
            Some((200, rules(&["deletion", "pull_request"])))
        }
        ("GET", "repos/acme/app/rules/branches/release/x?per_page=100") => Some((
            200,
            rules(&["deletion", "non_fast_forward", "required_status_checks"]),
        )),
        ("GET", "repos/acme/app/rules/branches/unread?per_page=100") => Some((
            403,
            json!({"message": "Resource not accessible by integration"}),
        )),
        ("GET", p) if p.starts_with("repos/acme/app/rules/branches/") => Some((200, json!([]))),
        ("GET", "repos/acme/app/branches/stable/protection") => Some((
            200,
            json!({"required_pull_request_reviews": {"required_approving_review_count": 1}}),
        )),
        ("GET", "repos/acme/app/branches/frozen/protection") => Some((
            200,
            json!({"restrictions": {"users": [], "teams": [], "apps": []},
                   "block_creations": {"enabled": true}}),
        )),
        ("GET", "repos/acme/app/branches/pushers/protection") => Some((
            200,
            json!({"restrictions": {"users": [], "teams": [], "apps": []},
                   "block_creations": {"enabled": false}}),
        )),
        ("GET", "repos/acme/app/branches/classic-checks/protection") => Some((
            200,
            json!({"required_status_checks": {"strict": true, "contexts": ["ci"]},
                   "allow_deletions": {"enabled": false}}),
        )),
        // Classic protection that would vouch, behind rules the forge would not show.
        ("GET", "repos/acme/app/branches/unread/protection") => Some((
            200,
            json!({"required_pull_request_reviews": {"required_approving_review_count": 1}}),
        )),
        ("GET", p) if p.ends_with("/protection") => no_classic,
        _ => github_reads(method, path, call),
    }
}

fn github_vouchers() -> Vec<HeadSha> {
    let (forge, _, _) = build(Kind::GitHub, github_protection, vec![]);
    forge.protected_tips(&repo("acme/app")).unwrap()
}

#[test]
fn a_github_branch_protected_only_by_a_pattern_ruleset_that_stops_no_push_does_not_vouch() {
    assert!(!github_vouchers().contains(&sha('a')));
}

#[test]
fn a_github_branch_protected_against_deletion_alone_does_not_vouch() {
    assert!(!github_vouchers().contains(&sha('1')));
}

#[test]
fn a_github_branch_whose_classic_protection_only_requires_a_check_does_not_vouch() {
    assert!(!github_vouchers().contains(&sha('b')));
}

#[test]
fn a_github_branch_whose_rulesets_require_a_pull_request_or_restrict_updates_and_restrict_creations_vouches()
 {
    let vouchers = github_vouchers();
    assert!(vouchers.contains(&sha('5')), "{vouchers:?}");
    assert!(vouchers.contains(&sha('6')), "{vouchers:?}");
}

#[test]
fn a_github_branch_whose_ruleset_requires_a_pull_request_but_not_restricting_creations_does_not_vouch()
 {
    // A `release/*` or `~ALL` ruleset's rules come back for a branch a chat made itself.
    assert!(!github_vouchers().contains(&sha('d')));
}

#[test]
fn a_github_branch_ruled_by_a_pattern_ruleset_does_not_vouch() {
    let vouchers = github_vouchers();
    assert!(!vouchers.contains(&sha('f')), "{vouchers:?}");
    assert!(!vouchers.contains(&sha('2')), "{vouchers:?}");
}

#[test]
fn a_github_branch_whose_creations_only_a_pattern_ruleset_restricts_does_not_vouch() {
    assert!(!github_vouchers().contains(&sha('3')));
}

#[test]
fn a_github_branch_its_ruleset_excludes_does_not_vouch() {
    assert!(!github_vouchers().contains(&sha('4')));
}

#[test]
fn a_github_branch_whose_rulesets_conditions_cannot_be_read_does_not_vouch() {
    let vouchers = github_vouchers();
    assert!(!vouchers.contains(&sha('0')), "{vouchers:?}");
    assert!(!vouchers.contains(&sha('7')), "{vouchers:?}");
}

#[test]
fn a_github_branch_whose_rules_name_no_ruleset_does_not_vouch() {
    let (forge, _, _) = build(
        Kind::GitHub,
        |method, path, call| match path {
            "repos/acme/app/rules/branches/m75-policy?per_page=100" => {
                Some((200, json!([{"type": "pull_request"}, {"type": "creation"}])))
            }
            _ => github_protection(method, path, call),
        },
        vec![],
    );
    let vouchers = forge.protected_tips(&repo("acme/app")).unwrap();
    assert!(!vouchers.contains(&sha('5')), "{vouchers:?}");
}

#[test]
fn a_github_branch_whose_classic_protection_restricts_pushes_and_blocks_creations_vouches() {
    let vouchers = github_vouchers();
    assert!(vouchers.contains(&sha('9')), "{vouchers:?}");
}

#[test]
fn a_github_branch_whose_classic_protection_does_not_block_creations_does_not_vouch() {
    let vouchers = github_vouchers();
    assert!(!vouchers.contains(&sha('8')), "{vouchers:?}");
    assert!(!vouchers.contains(&sha('e')), "{vouchers:?}");
}

#[test]
fn a_github_branch_whose_rules_cannot_be_read_vouches_for_nothing() {
    assert!(!github_vouchers().contains(&sha('c')));
}

#[test]
fn github_vouches_for_exactly_the_branches_whose_rules_stop_a_direct_push() {
    assert_eq!(github_vouchers(), vec![sha('5'), sha('6'), sha('9')]);
}

#[test]
fn a_github_forge_that_does_not_list_its_protected_branches_vouches_for_nothing() {
    let (forge, _, _) = build(Kind::GitHub, github_protection, vec![]);
    assert!(forge.protected_tips(&repo("acme/other")).is_err());
}

/// A GitLab project's protected branches: `m75-policy` by its own name, maintainers alone
/// pushing; `frozen` by its own name, no one pushing; `release/x` by a `release/*` wildcard that
/// lets developers push; `open` by its own name, developers pushing; `main` by its own name,
/// maintainers alone pushing, and by a `ma*` wildcard that lets developers push; `named` by its
/// own name, one user allowed to push. Each lets maintainers alone merge, `frozen` no one, but
/// `merging`, whose own rule lets developers merge, `merger`, which lets one user merge, and
/// `unprotecting`, which lets developers unprotect it; `mixed` lets maintainers push and no one
/// or maintainers merge and unprotect.
fn gitlab_protection(method: &str, path: &str, call: &Call) -> Option<(u16, Value)> {
    let branch = |name: &str, protected: bool, c: char| -> Value {
        json!({"name": name, "protected": protected, "commit": {"id": sha(c).as_str()},
               "developers_can_push": false, "developers_can_merge": false})
    };
    let level = |n: u8| json!({"access_level": n, "user_id": null, "group_id": null});
    let rule = |name: &str, levels: Value| {
        let merge = if name == "frozen" {
            level(0)
        } else {
            level(40)
        };
        json!({"name": name, "push_access_levels": levels, "merge_access_levels": [merge]})
    };
    match (method, path) {
        ("GET", "projects/acme%2Fapp/repository/branches?per_page=100") => Some((
            200,
            json!([
                branch("main", true, '1'),
                branch("stale", false, '4'),
                branch("m75-policy", true, '5'),
                branch("frozen", true, '6'),
                branch("release/x", true, 'a'),
                branch("open", true, 'b'),
                branch("named", true, 'c'),
                branch("merging", true, 'd'),
                branch("merger", true, 'e'),
                branch("unprotecting", true, 'f'),
                branch("mixed", true, '7'),
            ]),
        )),
        ("GET", "projects/acme%2Fapp/protected_branches?per_page=100&page=2") => {
            Some((200, json!([])))
        }
        ("GET", "projects/acme%2Fapp/protected_branches?per_page=100&page=1") => Some((
            200,
            json!([
                rule("main", json!([level(40)])),
                rule("ma*", json!([level(30)])),
                rule("m75-policy", json!([level(40)])),
                rule("frozen", json!([level(0)])),
                rule("release/*", json!([level(30)])),
                rule("open", json!([level(30)])),
                rule(
                    "named",
                    json!([level(40),
                                     {"access_level": 40, "user_id": 12, "group_id": null}])
                ),
                json!({"name": "merging", "push_access_levels": [level(40)],
                       "merge_access_levels": [level(40), level(30)]}),
                json!({"name": "merger", "push_access_levels": [level(40)],
                       "merge_access_levels": [level(40),
                           {"access_level": 40, "user_id": 12, "group_id": null}]}),
                json!({"name": "unprotecting", "push_access_levels": [level(40)],
                       "merge_access_levels": [level(40)],
                       "unprotect_access_levels": [level(30)]}),
                json!({"name": "mixed", "push_access_levels": [level(40)],
                       "merge_access_levels": [level(0), level(40)],
                       "unprotect_access_levels": [level(40)]}),
            ]),
        )),
        _ => gitlab_reads(method, path, call),
    }
}

fn gitlab_vouchers() -> Vec<HeadSha> {
    let (forge, _, _) = build(Kind::GitLab, gitlab_protection, vec![]);
    forge.protected_tips(&repo("acme/app")).unwrap()
}

#[test]
fn a_gitlab_branch_protected_by_a_wildcard_does_not_vouch() {
    assert!(!gitlab_vouchers().contains(&sha('a')));
}

#[test]
fn a_gitlab_branch_a_wildcard_also_matches_does_not_vouch_even_with_its_own_rule() {
    assert!(!gitlab_vouchers().contains(&sha('1')));
}

#[test]
fn a_gitlab_branch_developers_or_a_named_user_may_push_to_does_not_vouch() {
    let vouchers = gitlab_vouchers();
    assert!(!vouchers.contains(&sha('b')), "{vouchers:?}");
    assert!(!vouchers.contains(&sha('c')), "{vouchers:?}");
}

#[test]
fn a_gitlab_branch_developers_may_merge_into_does_not_vouch() {
    // A developer allowed to merge may make a protected branch through the API.
    let vouchers = gitlab_vouchers();
    assert!(!vouchers.contains(&sha('d')), "{vouchers:?}");
}

#[test]
fn a_gitlab_branch_a_named_user_may_merge_into_does_not_vouch() {
    let vouchers = gitlab_vouchers();
    assert!(!vouchers.contains(&sha('e')), "{vouchers:?}");
}

#[test]
fn a_gitlab_branch_developers_may_unprotect_does_not_vouch() {
    let vouchers = gitlab_vouchers();
    assert!(!vouchers.contains(&sha('f')), "{vouchers:?}");
}

#[test]
fn gitlab_vouches_for_exactly_the_branches_its_own_rule_keeps_to_maintainers_or_no_one() {
    // Push, merge and unprotect levels all at no one (0) or maintainers (40), by role alone.
    assert_eq!(gitlab_vouchers(), vec![sha('5'), sha('6'), sha('7')]);
}

/// **A group's rule GitLab applies beside the project's** (#10084): the project's own rules keep
/// `m75-policy`, `frozen` and `mixed` to maintainers, but a group rule the project's list leaves
/// out may let developers push or merge. GitLab works each branch's `developers_can_push` and
/// `developers_can_merge` out from every rule that applies, so a branch vouches only where both
/// say no, and a record that says neither does not vouch. Before, the project's rules alone
/// decided, and all three vouched.
#[test]
fn a_gitlab_branch_its_own_flags_let_developers_push_or_merge_does_not_vouch() {
    let (forge, _, _) = build(
        Kind::GitLab,
        |method, path, call| match path {
            "projects/acme%2Fapp/repository/branches?per_page=100" => Some((
                200,
                json!([
                    {"name": "m75-policy", "protected": true, "commit": {"id": sha('5').as_str()},
                     "developers_can_push": true, "developers_can_merge": false},
                    {"name": "frozen", "protected": true, "commit": {"id": sha('6').as_str()},
                     "developers_can_push": false, "developers_can_merge": true},
                    {"name": "mixed", "protected": true, "commit": {"id": sha('7').as_str()}},
                ]),
            )),
            _ => gitlab_protection(method, path, call),
        },
        vec![],
    );
    let vouchers = forge.protected_tips(&repo("acme/app")).unwrap();
    assert!(vouchers.is_empty(), "{vouchers:?}");
}

#[test]
fn a_gitlab_rule_that_shows_no_merge_levels_does_not_vouch() {
    let rules = [json!({"name": "keep", "push_access_levels": [{"access_level": 40}]})];
    assert!(!gitlab_stops_a_push(&rules, "keep"));
    let rules = [
        json!({"name": "keep", "push_access_levels": [{"access_level": 40}],
                        "merge_access_levels": []}),
    ];
    assert!(!gitlab_stops_a_push(&rules, "keep"));
}

#[test]
fn a_gitlab_forge_whose_rules_cannot_be_read_vouches_for_nothing() {
    // The branches are listed, the protection rules are not.
    let (forge, _, _) = build(
        Kind::GitLab,
        |method, path, call| match path {
            "projects/acme%2Fapp/protected_branches?per_page=100&page=1" => {
                Some((403, json!({"message": "403 Forbidden"})))
            }
            _ => gitlab_protection(method, path, call),
        },
        vec![],
    );
    assert!(forge.protected_tips(&repo("acme/app")).is_err());
    let (forge, _, _) = build(Kind::GitLab, gitlab_protection, vec![]);
    assert!(forge.protected_tips(&repo("acme/other")).is_err());
}

#[test]
fn a_gitlab_page_of_a_hundred_protected_branch_rules_vouches_for_nothing() {
    // A wildcard rule past the first page would be missed, so a full page is not read as all.
    let (forge, _, _) = build(
        Kind::GitLab,
        |method, path, call| match path {
            "projects/acme%2Fapp/protected_branches?per_page=100&page=1" => {
                let mut rules = vec![json!({"name": "m75-policy",
                    "push_access_levels": [{"access_level": 40}]})];
                rules.extend((1..100).map(|n| {
                    json!({"name": format!("keep-{n}"),
                           "push_access_levels": [{"access_level": 40}]})
                }));
                Some((200, Value::Array(rules)))
            }
            _ => gitlab_protection(method, path, call),
        },
        vec![],
    );
    assert!(forge.protected_tips(&repo("acme/app")).is_err());
}

/// **Where GitLab's rules end is its `x-next-page` to say** (#10046): a host may serve fewer
/// rules a page than the 100 asked. Here it serves `m75-policy`'s own rule, for maintainers,
/// alone on the first page, and an `m*` wildcard that lets developers push on the second: the
/// branch does not vouch. A reader that took the short first page as the whole list vouched for
/// it. The host answers the rules' first page whether or not the read names a page.
#[test]
fn a_gitlab_wildcard_on_a_later_page_of_rules_keeps_a_branch_from_vouching() {
    let (forge, _, _) = build(
        Kind::GitLab,
        |method, path, call| {
            let maintainers = json!([{"access_level": 40, "user_id": null, "group_id": null}]);
            let developers = json!([{"access_level": 30, "user_id": null, "group_id": null}]);
            let rule = |name: &str, push: &Value| {
                json!({"name": name, "push_access_levels": push,
                       "merge_access_levels": maintainers.clone()})
            };
            match path {
                "projects/acme%2Fapp/protected_branches?per_page=100"
                | "projects/acme%2Fapp/protected_branches?per_page=100&page=1" => {
                    Some((200, json!([rule("m75-policy", &maintainers)])))
                }
                "projects/acme%2Fapp/protected_branches?per_page=100&page=2" => {
                    Some((200, json!([rule("m*", &developers)])))
                }
                "projects/acme%2Fapp/protected_branches?per_page=100&page=3" => {
                    Some((200, json!([])))
                }
                _ => gitlab_protection(method, path, call),
            }
        },
        vec![],
    );
    let vouchers = forge.protected_tips(&repo("acme/app")).unwrap();
    assert!(!vouchers.contains(&sha('5')), "{vouchers:?}");
}

/// `gitlab_protection`, with acme/app in the subgroup acme/team: acme's protected branch rules
/// are `top`, acme/team's `team`, each answered on its first page (and an empty second), or
/// `(status, body)` where it is refused or fails.
fn in_groups(
    top: (u16, Value),
    team: (u16, Value),
) -> impl Fn(&str, &str, &Call) -> Option<(u16, Value)> + Send + Sync + 'static {
    move |method, path, call| match path {
        "projects/acme%2Fapp" => Some((
            200,
            json!({"default_branch": "main", "id": 9,
                   "namespace": {"id": 7, "kind": "group", "full_path": "acme/team"}}),
        )),
        "groups/acme/protected_branches?per_page=100&page=1" => Some(top.clone()),
        "groups/acme%2Fteam/protected_branches?per_page=100&page=1" => Some(team.clone()),
        p if p.starts_with("groups/") && p.ends_with("&page=2") => Some((200, json!([]))),
        _ => gitlab_protection(method, path, call),
    }
}

fn kept_rule(name: &str) -> Value {
    let level = json!([{"access_level": 40, "user_id": null, "group_id": null}]);
    json!({"name": name, "push_access_levels": level, "merge_access_levels": level})
}

/// **A group's rule GitLab applies beside the project's may grant a named user, a group or a
/// deploy key** (#10188, item 1) while `developers_can_push` and `developers_can_merge` both
/// stay false: only the rule's own actors say so. So the rules of every group above the project
/// are read, and the actor check runs over them and the project's together. Here acme/team's
/// rule for `m75-policy` lets user 12 push and acme's lets a deploy key merge into `frozen`:
/// neither vouches. Before, the project's rules alone were read, and both vouched.
#[test]
fn a_gitlab_branch_a_group_rule_lets_a_named_actor_push_or_merge_does_not_vouch() {
    let named = json!({"name": "m75-policy",
        "push_access_levels": [{"access_level": 40, "user_id": null, "group_id": null},
                               {"access_level": 40, "user_id": 12, "group_id": null}],
        "merge_access_levels": [{"access_level": 40, "user_id": null, "group_id": null}]});
    let deploy = json!({"name": "frozen",
        "push_access_levels": [{"access_level": 0, "user_id": null, "group_id": null}],
        "merge_access_levels": [{"access_level": 40, "user_id": null, "group_id": null,
                                 "deploy_key_id": 3}]});
    let (forge, seen, _) = build(
        Kind::GitLab,
        in_groups((200, json!([deploy])), (200, json!([named]))),
        vec![],
    );
    let vouchers = forge.protected_tips(&repo("acme/app")).unwrap();
    assert_eq!(vouchers, vec![sha('7')], "{vouchers:?}");
    let asked: Vec<String> = calls(&seen).into_iter().map(|(_, _, path)| path).collect();
    assert!(
        asked.contains(&"groups/acme/protected_branches?per_page=100&page=1".to_owned()),
        "{asked:?}"
    );
}

/// A group's rules that keep a branch to maintainers, beside the project's, leave it vouching:
/// the group's lists, read whole, add nothing that lets anyone else push.
#[test]
fn a_gitlab_branch_its_groups_rules_also_keep_to_maintainers_vouches() {
    let (forge, _, _) = build(
        Kind::GitLab,
        in_groups(
            (200, json!([kept_rule("m75-policy")])),
            (200, json!([kept_rule("frozen")])),
        ),
        vec![],
    );
    let vouchers = forge.protected_tips(&repo("acme/app")).unwrap();
    assert_eq!(vouchers, vec![sha('5'), sha('6'), sha('7')]);
}

/// A group's wildcard rule that lets developers push decides against every branch it matches,
/// as the project's own wildcard does.
#[test]
fn a_gitlab_branch_a_group_wildcard_matches_does_not_vouch() {
    let developers = json!([{"access_level": 30, "user_id": null, "group_id": null}]);
    let wide = json!({"name": "m*", "push_access_levels": developers,
                      "merge_access_levels": developers});
    let (forge, _, _) = build(
        Kind::GitLab,
        in_groups((200, json!([])), (200, json!([wide]))),
        vec![],
    );
    let vouchers = forge.protected_tips(&repo("acme/app")).unwrap();
    assert_eq!(vouchers, vec![sha('6')], "{vouchers:?}");
}

/// **A group list unread vouches for nothing** (#10188, item 1): refused to the sign-in (`401`,
/// `403`, below the role it needs), not there (`404`, a tier or an edition without group rules),
/// failed, or an answer that is no list. A rule in it may let anyone push, so the hold fails
/// closed, never reads the project's rules alone.
#[test]
fn a_gitlab_group_whose_rules_are_unread_vouches_for_nothing() {
    let answers = [
        (403, json!({"message": "403 Forbidden"})),
        (401, json!({"message": "401 Unauthorized"})),
        (404, json!({"message": "404 Not found"})),
        (502, json!({"message": "502 Bad Gateway"})),
        (200, json!({"message": "not a list"})),
    ];
    for answer in answers {
        let shown = answer.1.to_string();
        let (forge, _, _) = build(
            Kind::GitLab,
            in_groups((200, json!([])), answer.clone()),
            vec![],
        );
        let got = forge.protected_tips(&repo("acme/app"));
        assert!(got.is_err(), "subgroup {shown}: {got:?}");
        let (forge, _, _) = build(Kind::GitLab, in_groups(answer, (200, json!([]))), vec![]);
        let got = forge.protected_tips(&repo("acme/app"));
        assert!(got.is_err(), "top group {shown}: {got:?}");
    }
}

/// A project record whose namespace is missing or of a kind purlis does not know vouches for
/// nothing: it cannot say which groups' rules apply.
#[test]
fn a_gitlab_project_whose_group_cannot_be_told_vouches_for_nothing() {
    for namespace in [
        json!(null),
        json!({"id": 7, "kind": "organization", "full_path": "acme"}),
        json!({"id": 7, "kind": "group"}),
    ] {
        let shown = namespace.to_string();
        let (forge, _, _) = build(
            Kind::GitLab,
            move |method, path, call| match path {
                "projects/acme%2Fapp" => Some((
                    200,
                    json!({"default_branch": "main", "id": 9, "namespace": namespace.clone()}),
                )),
                _ => gitlab_protection(method, path, call),
            },
            vec![],
        );
        let got = forge.protected_tips(&repo("acme/app"));
        assert!(got.is_err(), "{shown}: {got:?}");
    }
}

#[test]
fn a_gitlab_wildcard_matches_as_gitlab_matches_it() {
    assert!(wildcard_matches("release/*", "release/x"));
    assert!(wildcard_matches("release/*", "release/a/b"));
    assert!(wildcard_matches("*-stable", "1-0-stable"));
    assert!(wildcard_matches("*", "m75-policy"));
    assert!(wildcard_matches("m*-po*y", "m75-policy"));
    assert!(!wildcard_matches("release/*", "m75-policy"));
    assert!(!wildcard_matches("*-stable", "stable-1"));
    assert!(!wildcard_matches("ma*n", "main2"));
}
#[test]
fn gitlab_makes_a_tag_at_the_commit_and_a_release_with_no_ref() {
    let (forge, seen, _) = build(Kind::GitLab, |_, _, _| Some((201, json!({}))), vec![]);
    let app = repo("acme/app");
    forge.create_tag(&app, &tag("v1"), &sha('2')).unwrap();
    forge
        .create_release(&app, &tag("v1"), "One", "Notes", false, false)
        .unwrap();
    let log = seen.lock().unwrap();
    assert_eq!(log[0].2, "projects/acme%2Fapp/repository/tags");
    assert_eq!(field(&log[0].3, "ref").as_deref(), Some(sha('2').as_str()));
    assert_eq!(log[1].2, "projects/acme%2Fapp/releases");
    assert_eq!(field(&log[1].3, "tag_name").as_deref(), Some("v1"));
    assert_eq!(field(&log[1].3, "description").as_deref(), Some("Notes"));
    assert_eq!(field(&log[1].3, "ref"), None);
}

#[test]
fn gitlab_has_no_draft_or_prerelease_so_none_is_made_as_something_else() {
    let (forge, seen, _) = build(Kind::GitLab, |_, _, _| Some((201, json!({}))), vec![]);
    let said = forge
        .create_release(&repo("acme/app"), &tag("v1"), "", "n", true, false)
        .unwrap_err();
    assert!(said.contains("no draft"), "{said}");
    assert!(seen.lock().unwrap().is_empty());
}

#[test]
fn gitlab_forks_with_no_namespace_named() {
    let (forge, seen, _) = build(
        Kind::GitLab,
        |_, _, _| Some((201, json!({"path_with_namespace": "ada/app", "id": 12}))),
        vec![],
    );
    let made = forge.make_fork(&repo("acme/app"), "9").unwrap();
    assert_eq!(made.path, "ada/app");
    assert!(seen.lock().unwrap()[0].3.fields.is_empty());
}

fn gitlab_push_forge(parent_of_commit: char) -> (Box<dyn HeldForge>, Seen) {
    let (forge, seen, _) = build(
        Kind::GitLab,
        move |method, path, _| match (method, path) {
            ("GET", "projects/acme%2Fapp/repository/branches/ci") => {
                Some((200, json!({"commit": {"id": sha('1').as_str()}})))
            }
            ("POST", "projects/acme%2Fapp/repository/commits") => Some((
                201,
                json!({"id": sha('e').as_str(), "parent_ids": [sha(parent_of_commit).as_str()]}),
            )),
            _ => None,
        },
        vec![
            TipChange {
                path: ".gitlab-ci.yml".into(),
                content: Some("a: 1\n".into()),
                executable: false,
                added: true,
            },
            TipChange {
                path: "x.sh".into(),
                content: Some("#!/bin/sh\n".into()),
                executable: true,
                added: false,
            },
            TipChange {
                path: "gone".into(),
                content: None,
                executable: false,
                added: false,
            },
        ],
    );
    (forge, seen)
}

#[test]
fn gitlab_pushes_the_changes_as_one_commit_with_the_everyday_sign_in() {
    let (forge, seen) = gitlab_push_forge('1');
    forge
        .push_tip(
            &repo("acme/app"),
            &Base::try_from("ci").unwrap(),
            &sha('9'),
            &sha('1'),
            false,
            None,
        )
        .unwrap();
    let log = seen.lock().unwrap();
    assert!(log.iter().all(|(who, ..)| who == "person"));
    let commit = log.last().unwrap();
    assert_eq!(commit.2, "projects/acme%2Fapp/repository/commits");
    assert_eq!(field(&commit.3, "branch").as_deref(), Some("ci"));
    assert_eq!(
        all(&commit.3, "actions[][action]"),
        ["create", "update", "delete"]
    );
    assert_eq!(
        all(&commit.3, "actions[][file_path]"),
        [".gitlab-ci.yml", "x.sh", "gone"]
    );
    assert_eq!(field(&commit.3, "start_sha"), None);
}

#[test]
fn gitlab_pushes_nothing_when_the_branch_is_no_longer_at_the_base() {
    let (forge, seen) = gitlab_push_forge('1');
    let said = forge
        .push_tip(
            &repo("acme/app"),
            &Base::try_from("ci").unwrap(),
            &sha('9'),
            &sha('5'),
            false,
            None,
        )
        .unwrap_err()
        .to_string();
    assert!(said.contains("no longer at"), "{said}");
    assert!(seen.lock().unwrap().iter().all(|(_, m, ..)| m == "GET"));
}

#[test]
fn gitlab_says_so_when_the_branch_moved_between_the_read_and_the_commit() {
    let (forge, _) = gitlab_push_forge('4');
    let said = forge
        .push_tip(
            &repo("acme/app"),
            &Base::try_from("ci").unwrap(),
            &sha('9'),
            &sha('1'),
            false,
            None,
        )
        .unwrap_err()
        .to_string();
    assert!(said.contains("moved while the push was made"), "{said}");
}

#[test]
fn a_gitlab_commit_made_with_an_id_that_does_not_parse_has_failed_and_was_sent() {
    let (forge, seen, _) = build(
        Kind::GitLab,
        |method, path, _| match (method, path) {
            ("GET", "projects/acme%2Fapp/repository/branches/ci") => {
                Some((200, json!({"commit": {"id": sha('1').as_str()}})))
            }
            ("POST", "projects/acme%2Fapp/repository/commits") => Some((
                201,
                json!({"id": "not a commit", "parent_ids": [sha('1').as_str()]}),
            )),
            _ => None,
        },
        vec![TipChange {
            path: ".gitlab-ci.yml".into(),
            content: Some("a: 1\n".into()),
            executable: false,
            added: true,
        }],
    );
    let why = forge
        .push_tip(
            &repo("acme/app"),
            &Base::try_from("ci").unwrap(),
            &sha('9'),
            &sha('1'),
            false,
            None,
        )
        .unwrap_err();
    // The forge made the commit: that is never purlis's own refusal to send.
    assert!(matches!(why, PushError::Failed(_)), "{why:?}");
    assert!(
        seen.lock().unwrap().iter().any(|(_, m, ..)| m == "POST"),
        "the commit was sent"
    );
}

#[test]
fn a_credential_source_is_the_only_token_the_person_transport_reads() {
    use crate::forge::credential::{Credential, CredentialError, CredentialSource};
    struct None_;
    impl CredentialSource for None_ {
        fn credential_for(&self, host: &str) -> Result<Credential, CredentialError> {
            Err(CredentialError::None {
                host: host.to_owned(),
                how: "Sign in.".to_owned(),
            })
        }
    }
    let tokens = CredentialTokens::new("github.com", Arc::new(None_));
    assert!(tokens.token().is_err());
}

// Round 2 ---------------------------------------------------------------------------------

const HOSTILE_REVS: [&str; 5] = [
    "../../../other/private/commits/main",
    "/etc/passwd",
    "main@{1}",
    "a b",
    "x\u{0}y",
];

#[test]
fn a_rev_that_walks_the_api_is_refused_before_any_call_on_both_adapters() {
    for kind in [Kind::GitHub, Kind::GitLab] {
        let (forge, seen, _) = build(kind, |_, _, _| Some((200, json!({}))), vec![]);
        for rev in HOSTILE_REVS {
            assert!(forge.rev_commit(&repo("acme/app"), rev).is_err(), "{rev}");
        }
        assert!(seen.lock().unwrap().is_empty(), "{kind:?}");
    }
}

#[test]
fn a_branch_name_with_a_slash_is_one_path_segment_of_the_commit_route() {
    let (forge, seen, _) = build(
        Kind::GitHub,
        |_, _, _| Some((200, json!({"sha": sha('2').as_str()}))),
        vec![],
    );
    forge.rev_commit(&repo("acme/app"), "feature/x").unwrap();
    assert_eq!(
        seen.lock().unwrap()[0].2,
        "repos/acme/app/commits/feature%2Fx"
    );
}

#[test]
fn github_parents_a_new_branch_on_the_shown_base_though_the_default_branch_moved() {
    let (forge, seen, _) = build(
        Kind::GitHub,
        |method, path, _| match (method, path) {
            // The default branch is now at 5, not the 1 the ask showed.
            ("GET", "repos/acme/app/git/ref/heads/main") => Some((
                200,
                json!({"object": {"type": "commit", "sha": sha('5').as_str()}}),
            )),
            ("GET", p) if p == format!("repos/acme/app/git/commits/{}", sha('1').as_str()) => {
                Some((200, json!({"tree": {"sha": "t0"}})))
            }
            ("POST", "repos/acme/app/git/blobs") => Some((201, json!({"sha": "b1"}))),
            ("POST", "repos/acme/app/git/trees") => Some((201, json!({"sha": "t1"}))),
            ("POST", "repos/acme/app/git/commits") => {
                Some((201, json!({"sha": sha('c').as_str()})))
            }
            ("POST", "repos/acme/app/git/refs") => Some((201, json!({}))),
            _ => None,
        },
        workflow_file(),
    );
    let secret = Secret::new("wf".to_owned());
    forge
        .push_tip(
            &repo("acme/app"),
            &Base::try_from("ci").unwrap(),
            &sha('9'),
            &sha('1'),
            true,
            Some(&secret),
        )
        .unwrap();
    let log = seen.lock().unwrap();
    let commit = log
        .iter()
        .find(|(_, m, p, _)| m == "POST" && p == "repos/acme/app/git/commits")
        .unwrap();
    assert_eq!(all(&commit.3, "parents[]"), [sha('1').as_str()]);
    assert!(log.iter().all(|(_, _, p, _)| !p.ends_with("heads/main")));
}

#[test]
fn github_refuses_a_branch_rewound_to_an_ancestor_of_the_base() {
    let (forge, seen, _) = build(
        Kind::GitHub,
        |method, path, _| match (method, path) {
            ("GET", "repos/acme/app/git/ref/heads/ci") => Some((
                200,
                json!({"object": {"type": "commit", "sha": sha('0').as_str()}}),
            )),
            _ => Some((200, json!({"sha": "x", "tree": {"sha": "t"}}))),
        },
        workflow_file(),
    );
    let secret = Secret::new("wf".to_owned());
    let said = forge
        .push_tip(
            &repo("acme/app"),
            &Base::try_from("ci").unwrap(),
            &sha('9'),
            &sha('1'),
            false,
            Some(&secret),
        )
        .unwrap_err()
        .to_string();
    assert!(said.contains("no longer at"), "{said}");
    assert!(seen.lock().unwrap().iter().all(|(_, m, ..)| m == "GET"));
}

#[test]
fn gitlab_starts_a_new_branch_at_the_shown_base_though_the_default_branch_moved() {
    let (forge, seen, _) = build(
        Kind::GitLab,
        |method, path, _| match (method, path) {
            ("GET", "projects/acme%2Fapp") => Some((200, json!({"default_branch": "main"}))),
            ("GET", "projects/acme%2Fapp/repository/branches/main") => {
                Some((200, json!({"commit": {"id": sha('5').as_str()}})))
            }
            ("POST", "projects/acme%2Fapp/repository/commits") => Some((
                201,
                json!({"id": sha('e').as_str(), "parent_ids": [sha('1').as_str()]}),
            )),
            _ => None,
        },
        vec![TipChange {
            path: ".gitlab-ci.yml".into(),
            content: Some("a: 1\n".into()),
            executable: false,
            added: true,
        }],
    );
    forge
        .push_tip(
            &repo("acme/app"),
            &Base::try_from("ci").unwrap(),
            &sha('9'),
            &sha('1'),
            true,
            None,
        )
        .unwrap();
    let log = seen.lock().unwrap();
    let commit = log.last().unwrap();
    assert_eq!(
        field(&commit.3, "start_sha").as_deref(),
        Some(sha('1').as_str())
    );
}

#[test]
fn gitlab_forks_by_the_numeric_id_the_ask_showed() {
    let (forge, seen, _) = build(
        Kind::GitLab,
        |_, _, _| Some((201, json!({"path_with_namespace": "ada/app", "id": 12}))),
        vec![],
    );
    forge.make_fork(&repo("acme/app"), "9").unwrap();
    assert_eq!(seen.lock().unwrap()[0].2, "projects/9/fork");
}

#[test]
fn github_forks_nothing_when_the_repo_is_not_the_one_the_ask_showed() {
    let (forge, seen, _) = build(
        Kind::GitHub,
        |_, _, _| Some((200, json!({"id": 1}))),
        vec![],
    );
    assert!(forge.make_fork(&repo("acme/app"), "4242").is_err());
    assert!(seen.lock().unwrap().iter().all(|(_, m, ..)| m == "GET"));
}

// A tip behind its base (#7690) -----------------------------------------------------------

/// A repository whose `main` gained a release (CODEOWNERS deleted, a deploy file added) after
/// `work` was cut from it to change both CI files, read through a quarantine as a push is.
struct Behind {
    dir: tempfile::TempDir,
    root: std::path::PathBuf,
}

/// The forge, as the repository on this machine: every branch of it is fetched.
struct Local<'a>(&'a std::path::Path);

impl crate::heldact::BaseObjects for Local<'_> {
    fn fetch(&self, into: &std::path::Path, _: &HeadSha) -> Result<(), String> {
        let forge = self.0.to_string_lossy();
        let argv = [
            "fetch",
            "--quiet",
            "--no-tags",
            &forge,
            "+refs/heads/*:refs/forge/*",
        ];
        let run = crate::testgit::run(into, &argv);
        if run.ok() { Ok(()) } else { Err(run.err) }
    }
}

impl Behind {
    fn new() -> Behind {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap().join("forge");
        std::fs::create_dir_all(&root).unwrap();
        let s = Behind { dir, root };
        s.git(&["init", "-q", "-b", "main", "."]);
        s.write(".github/workflows/ci.yml", "on: push\n");
        s.write(".gitlab-ci.yml", "stages: [build]\n");
        s.write("CODEOWNERS", "* @owners\n");
        s.commit("one");
        s.git(&["checkout", "-q", "-b", "work"]);
        s.write(".github/workflows/ci.yml", "on: [push]\n");
        s.write(".gitlab-ci.yml", "stages: [build, test]\n");
        s.commit("the chat's change");
        s.git(&["checkout", "-q", "main"]);
        std::fs::remove_file(s.root.join("CODEOWNERS")).unwrap();
        s.write("deploy/other-app.txt", "replicas: 3\n");
        s.commit("release");
        s
    }

    fn git(&self, args: &[&str]) -> String {
        let mut argv = vec!["-c", "user.name=t", "-c", "user.email=t@example.invalid"];
        argv.extend_from_slice(args);
        let run = crate::testgit::run(&self.root, &argv);
        assert!(run.ok(), "git {args:?}: {}", run.err);
        run.out.trim().to_owned()
    }

    fn write(&self, file: &str, text: &str) {
        let at = self.root.join(file);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, text).unwrap();
    }

    fn commit(&self, message: &str) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", message]);
    }

    fn sha(&self, rev: &str) -> HeadSha {
        HeadSha::try_from(self.git(&["rev-parse", rev])).unwrap()
    }

    /// A quarantine holding the forge's commits, the one store a push's files are read from.
    fn quarantine(&self) -> crate::heldact::Quarantine {
        let parent = self.dir.path().join("quarantines");
        crate::heldact::Quarantine::open(&parent, &self.sha("main"), &Local(&self.root)).unwrap()
    }
}

/// A forge that answers every call of a push to a branch `work` it does not have yet, its commit
/// parented on `base`.
fn answers_every_push(
    base: &HeadSha,
) -> impl Fn(&str, &str, &Call) -> Option<(u16, Value)> + Send + Sync + 'static {
    let base = base.as_str().to_owned();
    move |method, path, _| match (method, path) {
        ("GET", p) if p.contains("/git/commits/") => Some((200, json!({"tree": {"sha": "t0"}}))),
        ("POST", p) if p.ends_with("git/blobs") => Some((201, json!({"sha": "b1"}))),
        ("POST", p) if p.ends_with("git/trees") => Some((201, json!({"sha": "t1"}))),
        ("POST", p) if p.ends_with("git/commits") => Some((201, json!({"sha": sha('c').as_str()}))),
        ("POST", p) if p.ends_with("git/refs") => Some((201, json!({}))),
        ("POST", p) if p.ends_with("repository/commits") => Some((
            201,
            json!({"id": sha('e').as_str(), "parent_ids": [base.as_str()]}),
        )),
        _ => None,
    }
}

/// Every call that was not a read.
fn writes(seen: &Seen) -> Vec<(String, String, String)> {
    calls(seen)
        .into_iter()
        .filter(|(_, method, _)| method != "GET")
        .collect()
}

#[test]
fn neither_adapter_sends_anything_for_a_tip_that_does_not_contain_the_base() {
    let s = Behind::new();
    let (main, tip) = (s.sha("main"), s.sha("work"));
    for kind in [Kind::GitHub, Kind::GitLab] {
        let quarantine = s.quarantine();
        let files = Arc::new(quarantine.trees());
        let (forge, seen, _) = build_reading(kind, answers_every_push(&main), files);
        let secret = Secret::new("wf".to_owned());
        let said = forge
            .push_tip(
                &repo("acme/app"),
                &Base::try_from("work").unwrap(),
                &tip,
                &main,
                true,
                Some(&secret),
            )
            .unwrap_err()
            .to_string();
        assert!(said.contains("the branch is behind"), "{kind:?}: {said}");
        assert!(
            said.contains("purlis worktree update --merge"),
            "{kind:?}: {said}"
        );
        assert_eq!(writes(&seen), [], "{kind:?}");
    }
}

#[test]
fn both_adapters_send_only_the_branchs_own_files_once_it_contains_the_base() {
    let s = Behind::new();
    s.git(&["checkout", "-q", "work"]);
    s.git(&["merge", "-q", "--no-edit", "main"]);
    let (main, tip) = (s.sha("main"), s.sha("work"));
    for kind in [Kind::GitHub, Kind::GitLab] {
        let quarantine = s.quarantine();
        let files = Arc::new(quarantine.trees());
        let (forge, seen, _) = build_reading(kind, answers_every_push(&main), files);
        let secret = Secret::new("wf".to_owned());
        forge
            .push_tip(
                &repo("acme/app"),
                &Base::try_from("work").unwrap(),
                &tip,
                &main,
                true,
                Some(&secret),
            )
            .unwrap();
        let log = seen.lock().unwrap();
        let (paths, parent) = match kind {
            Kind::GitHub => {
                let tree = log
                    .iter()
                    .find(|(_, _, p, _)| p.ends_with("git/trees"))
                    .unwrap();
                let commit = log
                    .iter()
                    .find(|(_, m, p, _)| m == "POST" && p.ends_with("git/commits"))
                    .unwrap();
                (all(&tree.3, "tree[][path]"), all(&commit.3, "parents[]"))
            }
            Kind::GitLab => {
                let commit = log
                    .iter()
                    .find(|(_, _, p, _)| p.ends_with("repository/commits"))
                    .unwrap();
                (
                    all(&commit.3, "actions[][file_path]"),
                    all(&commit.3, "start_sha"),
                )
            }
        };
        // The chat changed both CI files; main's CODEOWNERS and deploy file are not in the commit.
        assert_eq!(
            paths,
            [".github/workflows/ci.yml", ".gitlab-ci.yml"],
            "{kind:?}"
        );
        assert_eq!(parent, [main.as_str()], "{kind:?}");
    }
}

// A push that fails says whether pressing again may work (#7691) --------------------------

/// GitHub's push forge, with the call of `method` to `path` answered `status` instead: `0` for
/// one never answered in time, `1` for one that got no HTTP answer at all, as `Http` fails.
fn github_push_failing_at(
    method: &'static str,
    path: &'static str,
    status: u16,
) -> Box<dyn HeldForge> {
    let (forge, ..) = build(
        Kind::GitHub,
        move |m, p, c| {
            if m == method && p == path {
                return Some((status, json!({"message": "Server Error"})));
            }
            github_push_answers(m, p, c)
        },
        workflow_file(),
    );
    forge
}

fn github_push_answers(method: &str, path: &str, _: &Call) -> Option<(u16, Value)> {
    match (method, path) {
        ("GET", "repos/acme/app/git/ref/heads/ci") => Some((
            200,
            json!({"object": {"type": "commit", "sha": sha('1').as_str()}}),
        )),
        ("GET", p) if p == format!("repos/acme/app/git/commits/{}", sha('1').as_str()) => {
            Some((200, json!({"tree": {"sha": "t0"}})))
        }
        ("POST", "repos/acme/app/git/blobs") => Some((201, json!({"sha": "b1"}))),
        ("POST", "repos/acme/app/git/trees") => Some((201, json!({"sha": "t1"}))),
        ("POST", "repos/acme/app/git/commits") => Some((201, json!({"sha": sha('c').as_str()}))),
        ("PATCH", "repos/acme/app/git/refs/heads/ci") => Some((200, json!({}))),
        _ => None,
    }
}

fn push_to_ci(forge: &dyn HeldForge) -> PushError {
    let secret = Secret::new("wf".to_owned());
    forge
        .push_tip(
            &repo("acme/app"),
            &Base::try_from("ci").unwrap(),
            &sha('9'),
            &sha('1'),
            false,
            Some(&secret),
        )
        .unwrap_err()
}

#[test]
fn a_github_push_the_forge_answers_with_a_server_error_before_the_branch_moves_may_be_pressed_again()
 {
    let said = push_to_ci(&*github_push_failing_at(
        "POST",
        "repos/acme/app/git/trees",
        502,
    ));
    assert!(matches!(said, PushError::Again(_)), "{said:?}");
}

#[test]
fn a_github_push_the_forge_rate_limits_may_be_pressed_again() {
    let said = push_to_ci(&*github_push_failing_at(
        "POST",
        "repos/acme/app/git/blobs",
        429,
    ));
    assert!(matches!(said, PushError::Again(_)), "{said:?}");
}

#[test]
fn a_github_push_that_times_out_before_the_branch_moves_may_be_pressed_again() {
    let said = push_to_ci(&*github_push_failing_at(
        "POST",
        "repos/acme/app/git/commits",
        0,
    ));
    assert!(matches!(said, PushError::Again(_)), "{said:?}");
}

#[test]
fn a_github_push_that_times_out_moving_the_branch_cannot_say_whether_it_was_pushed() {
    let said = push_to_ci(&*github_push_failing_at(
        "PATCH",
        "repos/acme/app/git/refs/heads/ci",
        0,
    ));
    assert!(matches!(said, PushError::Unknown(_)), "{said:?}");
}

#[test]
fn a_github_push_whose_connection_fails_before_the_branch_moves_may_be_pressed_again() {
    // The production transport says a timeout or a reset as `Missing`, not `Timeout` (#8254).
    let said = push_to_ci(&*github_push_failing_at(
        "POST",
        "repos/acme/app/git/commits",
        1,
    ));
    assert!(matches!(said, PushError::Again(_)), "{said:?}");
}

#[test]
fn a_github_push_whose_connection_fails_moving_the_branch_cannot_say_whether_it_was_pushed() {
    let said = push_to_ci(&*github_push_failing_at(
        "PATCH",
        "repos/acme/app/git/refs/heads/ci",
        1,
    ));
    assert!(matches!(said, PushError::Unknown(_)), "{said:?}");
}

#[test]
fn a_github_push_whose_branch_update_the_forge_refuses_has_failed() {
    // A push rule or a protected branch: a definite answer, which pressing again cannot change.
    let said = push_to_ci(&*github_push_failing_at(
        "PATCH",
        "repos/acme/app/git/refs/heads/ci",
        422,
    ));
    assert!(matches!(said, PushError::Failed(_)), "{said:?}");
}

#[test]
fn a_gitlab_push_whose_commit_times_out_cannot_say_whether_it_was_pushed() {
    let (forge, _, _) = build(
        Kind::GitLab,
        |method, path, _| match (method, path) {
            ("GET", "projects/acme%2Fapp/repository/branches/ci") => {
                Some((200, json!({"commit": {"id": sha('1').as_str()}})))
            }
            ("POST", "projects/acme%2Fapp/repository/commits") => Some((0, json!({}))),
            _ => None,
        },
        workflow_file(),
    );
    let said = forge
        .push_tip(
            &repo("acme/app"),
            &Base::try_from("ci").unwrap(),
            &sha('9'),
            &sha('1'),
            false,
            None,
        )
        .unwrap_err();
    assert!(matches!(said, PushError::Unknown(_)), "{said:?}");
}

#[test]
fn a_gitlab_push_whose_commit_connection_fails_cannot_say_whether_it_was_pushed() {
    let (forge, _, _) = build(
        Kind::GitLab,
        |method, path, _| match (method, path) {
            ("GET", "projects/acme%2Fapp/repository/branches/ci") => {
                Some((200, json!({"commit": {"id": sha('1').as_str()}})))
            }
            ("POST", "projects/acme%2Fapp/repository/commits") => Some((1, json!({}))),
            _ => None,
        },
        workflow_file(),
    );
    let said = forge
        .push_tip(
            &repo("acme/app"),
            &Base::try_from("ci").unwrap(),
            &sha('9'),
            &sha('1'),
            false,
            None,
        )
        .unwrap_err();
    assert!(matches!(said, PushError::Unknown(_)), "{said:?}");
}

#[test]
fn a_gitlab_push_whose_branch_read_connection_fails_may_be_pressed_again() {
    let (forge, _, _) = build(
        Kind::GitLab,
        |_, _, _| Some((1, json!({}))),
        workflow_file(),
    );
    let said = forge
        .push_tip(
            &repo("acme/app"),
            &Base::try_from("ci").unwrap(),
            &sha('9'),
            &sha('1'),
            false,
            None,
        )
        .unwrap_err();
    assert!(matches!(said, PushError::Again(_)), "{said:?}");
}

#[test]
fn a_gitlab_push_whose_branch_read_fails_with_a_server_error_may_be_pressed_again() {
    let (forge, _, _) = build(
        Kind::GitLab,
        |_, _, _| Some((503, json!({"message": "Service Unavailable"}))),
        workflow_file(),
    );
    let said = forge
        .push_tip(
            &repo("acme/app"),
            &Base::try_from("ci").unwrap(),
            &sha('9'),
            &sha('1'),
            false,
            None,
        )
        .unwrap_err();
    assert!(matches!(said, PushError::Again(_)), "{said:?}");
}

#[test]
fn a_held_tag_and_release_are_listed_in_the_forge_write_log_as_the_windows_with_the_asking_chat() {
    let store = tempfile::tempdir().unwrap();
    let (forge, _, _) = build(Kind::GitHub, |_, _, _| Some((201, json!({}))), vec![]);
    crate::forge::writelog::listed_under(store.path(), || {
        forge
            .create_tag(&repo("acme/app"), &tag("v1"), &sha('2'))
            .unwrap();
        forge
            .create_release(&repo("acme/app"), &tag("v1"), "One", "Notes", false, false)
            .unwrap();
    });
    let listed = crate::forge::writelog::entries(store.path());
    let lines: Vec<(&str, Option<&str>, &str, &str)> = listed
        .iter()
        .map(|w| {
            (
                w.by.as_str(),
                w.repo.as_deref(),
                w.method.as_str(),
                w.operation.as_str(),
            )
        })
        .collect();
    assert_eq!(
        lines,
        [
            ("window", Some("acme/app"), "POST", "repos/{}/{}/git/refs"),
            ("window", Some("acme/app"), "POST", "repos/{}/{}/releases"),
        ]
    );
    assert!(
        listed
            .iter()
            .all(|w| w.outcome == crate::forge::writelog::Outcome::Done
                && w.chat.as_deref() == Some("7"))
    );
}

/// **An access level vouches only by its role** (#10209, item 2): every key of it other than
/// `id`, `access_level` and `access_level_description` must be absent or null, so a grant key
/// GitLab adds later (a custom role, say) set beside `access_level: 40` never vouches. Before,
/// only `user_id`, `group_id` and `deploy_key_id` were refused, and such a level vouched.
#[test]
fn a_gitlab_access_level_with_an_unknown_grant_key_set_does_not_vouch() {
    let custom = json!({"name": "m75-policy",
        "push_access_levels": [{"id": 1, "access_level": 40,
                                "access_level_description": "Maintainers",
                                "user_id": null, "group_id": null, "deploy_key_id": null,
                                "member_role_id": 5}],
        "merge_access_levels": [{"id": 2, "access_level": 40,
                                 "access_level_description": "Maintainers"}]});
    let (forge, _, _) = build(
        Kind::GitLab,
        in_groups((200, json!([kept_rule("frozen")])), (200, json!([custom]))),
        vec![],
    );
    let vouchers = forge.protected_tips(&repo("acme/app")).unwrap();
    assert_eq!(vouchers, vec![sha('6'), sha('7')], "{vouchers:?}");
}

/// **Not there is a 404 the answer ends with** (#10261): the transport's status where it saw
/// one, else the status said last on its line. A failure whose message quotes `HTTP 404` is a
/// failure, never "not there".
#[test]
fn only_a_line_final_404_is_not_there() {
    let quoting = Reply {
        code: 1,
        out: r#"{"message":"upstream HTTP 404"}"#.to_owned(),
        err: "upstream HTTP 404 (HTTP 502)".to_owned(),
        status: Some(502),
        headers: vec![],
    };
    assert!(!not_there(&quoting));
    let cli = |err: &str| Reply::of(1, String::new(), err.to_owned());
    assert!(!not_there(&cli(
        "glab: upstream said HTTP 404 (HTTP 502)\n"
    )));
    assert!(!not_there(&cli(
        "glab: 404 Not Found (HTTP 404)\nglab: HTTP 502\n"
    )));
    // Said bare, it names no message of the forge's: a proxy's page, never "not there" (#10346).
    assert!(!not_there(&cli("glab: HTTP 404\n")));
    assert!(!not_there(&cli("gh: HTTP 404\n")));
    assert!(not_there(&cli("glab: 404 Not Found (HTTP 404)\n")));
    let native = Reply {
        status: Some(404),
        err: "404 Not Found (HTTP 404)".to_owned(),
        ..quoting
    };
    assert!(not_there(&native));
}
