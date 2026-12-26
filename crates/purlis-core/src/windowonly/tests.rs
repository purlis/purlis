// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A window-only refusal raises one ask carrying its control, against a plane of real clones
//! (git runs locally, no forge is asked) and a config home of its own.

use std::path::{Path, PathBuf};

use super::*;

/// Runs git in `dir`, which must succeed.
fn git(dir: &Path, args: &[&str]) {
    let mut c = std::process::Command::new("git");
    c.arg("-C").arg(dir).args(args);
    assert!(
        crate::forklock::output(&mut c).unwrap().status.success(),
        "git {args:?}"
    );
}

/// A clone `name` in workspace `ws` of the plane at `root`, its `origin` at `url`.
fn a_clone(root: &Path, name: &str, url: &str) -> PathBuf {
    let clone = root.join("workspaces/ws").join(name);
    std::fs::create_dir_all(&clone).unwrap();
    git(&clone, &["init", "-q"]);
    git(&clone, &["remote", "add", "origin", url]);
    clone
}

fn trust_api() -> Control {
    Control::TrustClone {
        folder: "workspaces/ws/api".to_owned(),
        place: "github.com/acme/api".to_owned(),
    }
}

#[test]
fn a_window_only_refusal_raises_one_ask_carrying_its_control() {
    let plane = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let root = plane.path();
    a_clone(root, "api", "https://github.com/acme/api.git");
    let told = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    telling(root, {
        let told = Arc::clone(&told);
        Arc::new(move || {
            told.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        })
    });

    // The same chat refused twice for the same reason is one ask, and the window is told once.
    assert!(raise(root, 4, trust_api()));
    assert!(!raise(root, 4, trust_api()));
    let raised = every(root);
    assert_eq!(raised.len(), 1, "{raised:?}");
    assert_eq!(raised[0].session, 4);
    assert_eq!(raised[0].control, trust_api());
    assert_eq!(raised[0].control.label(), "Trust this clone");
    assert!(
        raised[0]
            .says()
            .starts_with("Trust this clone so chats can use GitHub"),
        "{}",
        raised[0].says()
    );
    assert_eq!(told.load(std::sync::atomic::Ordering::SeqCst), 1);

    // Pressing the control clears the refusal: the clone is recorded, and the ask is gone.
    let trusted = trust_this_clone(
        &HostScope::for_a_test(),
        home.path(),
        root,
        "workspaces/ws/api",
        "github.com/acme/api",
    )
    .unwrap();
    assert_eq!(trusted, "github.com/acme/api");
    assert!(crate::forge::gitcredential::vouch::trusted(
        home.path(),
        &root.join("workspaces/ws/api")
    ));
    assert_eq!(every(root), []);
    assert_eq!(told.load(std::sync::atomic::Ordering::SeqCst), 2);
}

#[test]
fn a_press_that_trusts_nothing_clears_no_refusal() {
    let plane = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let root = plane.path();
    a_clone(root, "api", "https://github.com/acme/other.git");
    raise(root, 4, trust_api());

    // Its remote changed since the ask was raised: nothing is trusted, and the ask stays.
    let refused = trust_this_clone(
        &HostScope::for_a_test(),
        home.path(),
        root,
        "workspaces/ws/api",
        "github.com/acme/api",
    );
    assert!(refused.is_err(), "{refused:?}");
    assert_eq!(every(root).len(), 1);
}

#[test]
fn a_chat_s_refusals_go_when_it_ends_and_no_other_chat_s() {
    let plane = tempfile::tempdir().unwrap();
    let root = plane.path();
    raise(root, 4, trust_api());
    raise(root, 5, trust_api());

    forget(root, 4);

    let left: Vec<u32> = every(root).iter().map(|one| one.session).collect();
    assert_eq!(left, [5]);
}

#[test]
fn a_new_ask_for_a_clone_at_another_place_replaces_the_chat_s_old_one() {
    let plane = tempfile::tempdir().unwrap();
    let root = plane.path();
    let moved = Control::TrustClone {
        folder: "workspaces/ws/api".to_owned(),
        place: "github.com/acme/moved".to_owned(),
    };
    raise(root, 4, trust_api());
    raise(root, 5, trust_api());

    // The clone's remote changed: chat 4's old ask would be a dead button, so the new one
    // replaces it rather than stacking. Chat 5's stays until chat 5 is refused again.
    assert!(raise(root, 4, moved.clone()));

    let left: Vec<(u32, Control)> = every(root)
        .into_iter()
        .map(|one| (one.session, one.control))
        .collect();
    assert_eq!(left, [(5, trust_api()), (4, moved)]);
}

#[test]
fn a_project_that_ended_keeps_no_ask_and_tells_no_one() {
    let plane = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let root = plane.path();
    let told = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    telling(root, {
        let told = Arc::clone(&told);
        Arc::new(move || {
            told.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        })
    });
    raise(root, 4, trust_api());
    raise(other.path(), 4, trust_api());
    let told_before = told.load(std::sync::atomic::Ordering::SeqCst);

    project_ended(root);

    assert_eq!(every(root), []);
    assert_eq!(every(other.path()).len(), 1, "another project's ask stays");
    // Its listener is gone: an ask raised later tells no one.
    raise(root, 6, trust_api());
    assert_eq!(told.load(std::sync::atomic::Ordering::SeqCst), told_before);
    project_ended(root);
    project_ended(other.path());
}

#[test]
fn a_window_only_refusal_is_raised_as_an_ask_as_policy_consents_runs() {
    // Q308b: the ask is `consents`'. Logged, it is not raised, and one line says it would be.
    for (policy, asked, lines) in [("", true, 0), ("consents = \"log\"\n", false, 1)] {
        let root = tempfile::tempdir().expect("a project");
        std::fs::write(
            crate::names::manifest(root.path()),
            format!("[policy]\ntemplate = \"strict\"\n{policy}"),
        )
        .expect("the manifest");
        assert_eq!(asks(root.path()), asked, "{policy:?}");
        let logged = crate::enforcement::read_log(root.path(), crate::enforcement::UNKNOWN_CHAT);
        assert_eq!(logged.len(), lines, "{policy:?}");
        assert!(
            logged
                .iter()
                .all(|line| line.family == "consents" && line.rule == "window-only.ask")
        );
    }
}

fn unowned(branch: &str) -> crate::forge::proxy::NotYours {
    crate::forge::proxy::NotYours {
        host: "github.com".to_owned(),
        repo: "acme/app".to_owned(),
        repo_id: 41,
        branch: branch.to_owned(),
    }
}

fn push_asks(root: &Path, session: Option<u32>) -> PushAsks {
    std::fs::write(
        crate::names::manifest(root),
        "[policy]\ntemplate = \"strict\"\n",
    )
    .expect("the manifest");
    PushAsks {
        root: root.to_path_buf(),
        chat: "chat-1".to_owned(),
        session: Box::new(move || session),
        owner_of: Box::new(|_, _, branch| (branch == "owned").then(|| "chat-2".to_owned())),
    }
}

#[test]
fn a_chat_that_has_ended_is_asked_nothing_and_asks_nothing() {
    use crate::forge::proxy::{BranchAsk, ChatId};
    let root = tempfile::tempdir().unwrap();
    let asks = push_asks(root.path(), None);
    assert_eq!(asks.ask(&ChatId::new("chat-1"), &[unowned("theirs")]), None);
    assert!(every(root.path()).is_empty());
}

#[test]
fn an_ask_says_who_owns_the_branch_where_and_that_allow_only_adds_to_its_history() {
    use crate::forge::proxy::{BranchAsk, ChatId};
    let root = tempfile::tempdir().unwrap();
    let asks = push_asks(root.path(), Some(5));
    asks.ask(&ChatId::new("chat-1"), &[unowned("owned")])
        .unwrap();
    asks.ask(&ChatId::new("chat-1"), &[unowned("nobody")])
        .unwrap();
    let said: Vec<String> = every(root.path()).iter().map(Refusal::says).collect();
    assert!(
        said[0].contains("owned in acme/app on github.com"),
        "{}",
        said[0]
    );
    assert!(said[0].contains("Chat chat-2 owns it"), "{}", said[0]);
    assert!(said[1].contains("Nobody owns it"), "{}", said[1]);
    // Allow never lets the chat replace the branch's history (floor item 6 of ADR 0125's
    // 2026-11-27 amendment; #7841), and the ask does not say it does.
    for one in &said {
        assert!(one.contains("it can add to the branch's history"), "{one}");
        assert!(!one.contains("replace"), "{one}");
    }
    project_ended(root.path());
}

#[test]
fn no_more_than_three_asks_wait_for_a_chat_and_one_is_raised_for_a_push() {
    use crate::forge::proxy::{BranchAsk, ChatId};
    let root = tempfile::tempdir().unwrap();
    let asks = push_asks(root.path(), Some(5));
    let chat = ChatId::new("chat-1");
    // A push of many branches raises one.
    let many: Vec<_> = (0..50).map(|n| unowned(&format!("b{n}"))).collect();
    asks.ask(&chat, &many).unwrap();
    assert_eq!(every(root.path()).len(), 1);
    asks.ask(&chat, &many).unwrap();
    asks.ask(&chat, &many).unwrap();
    assert_eq!(every(root.path()).len(), 3);
    let said = asks.ask(&chat, &many).unwrap();
    assert_eq!(
        every(root.path()).len(),
        3,
        "past the cap nothing is raised"
    );
    assert!(said.contains("already waiting"), "{said}");
    // Another chat has its own three.
    let other = push_asks(root.path(), Some(6));
    other.ask(&chat, &many).unwrap();
    assert_eq!(every(root.path()).len(), 4);
    project_ended(root.path());
}

/// A [`PushAsks`] for chat `chat-1`, session 5, in a project whose `[policy]` runs `consents` as
/// `consents`.
fn push_asks_under(root: &Path, consents: &str) -> PushAsks {
    std::fs::write(
        crate::names::manifest(root),
        format!("[policy]\ntemplate = \"strict\"\nconsents = \"{consents}\"\n"),
    )
    .expect("the manifest");
    PushAsks {
        root: root.to_path_buf(),
        chat: "chat-1".to_owned(),
        session: Box::new(|| Some(5)),
        owner_of: Box::new(|_, _, _| None),
    }
}

/// **A NotYourBranch refusal raises Let this chat push it whatever `consents` runs as** (ADR
/// 0125, amended 2026-11-27, §10; #7749): a family turned down never makes purlis stricter.
fn a_not_your_branch_push_raises_its_ask_under(consents: &str) {
    use crate::forge::proxy::{BranchAsk, ChatId};
    let root = tempfile::tempdir().unwrap();
    let asks = push_asks_under(root.path(), consents);
    let said = asks
        .ask(&ChatId::new("chat-1"), &[unowned("theirs")])
        .unwrap_or_else(|| panic!("an ask is raised under consents = {consents}"));
    assert!(
        said.contains("is waiting in the window"),
        "{consents}: {said}"
    );
    let raised = every(root.path());
    assert_eq!(raised.len(), 1, "{consents}: {raised:?}");
    assert_eq!(raised[0].control.label(), "Allow", "{consents}");
    project_ended(root.path());
}

#[test]
fn a_not_your_branch_push_raises_its_ask_under_consents_off() {
    a_not_your_branch_push_raises_its_ask_under("off");
}

#[test]
fn a_not_your_branch_push_raises_its_ask_under_consents_log() {
    a_not_your_branch_push_raises_its_ask_under("log");
}

#[test]
fn a_not_your_branch_push_raises_its_ask_under_consents_enforce() {
    a_not_your_branch_push_raises_its_ask_under("enforce");
}

#[test]
fn the_other_window_only_refusals_still_follow_consents() {
    // Every other window-only refusal (today, the forge's Trust this clone) is raised only where
    // `[policy] consents` enforces, as before #7749.
    for (consents, asked) in [("enforce", true), ("log", false), ("off", false)] {
        let root = tempfile::tempdir().unwrap();
        push_asks_under(root.path(), consents);
        assert_eq!(asks(root.path()), asked, "consents = {consents}");
    }
}

#[test]
fn pushes_served_at_once_never_raise_more_push_asks_than_the_cap() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().to_path_buf();
    let raised: usize = std::thread::scope(|s| {
        let handles: Vec<_> = (0..32)
            .map(|n| {
                let path = path.clone();
                s.spawn(move || {
                    let control = Control::LetChatPush {
                        chat: "chat-1".to_owned(),
                        host: "github.com".to_owned(),
                        repo: "acme/app".to_owned(),
                        repo_id: 7,
                        branch: format!("work-{n}"),
                    };
                    usize::from(raise_push_capped(
                        &path,
                        9,
                        control,
                        None,
                        MAX_PUSH_ASKS_WAITING,
                    ))
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).sum()
    });
    assert_eq!(raised, MAX_PUSH_ASKS_WAITING);
    assert_eq!(every(root.path()).len(), MAX_PUSH_ASKS_WAITING);
    forget(root.path(), 9);
}

// ---- the push asks outlive the run (#10507) ----

/// A project at a folder of its own whose push asks are kept in a store beside it, as the app
/// keeps them in the data home.
struct KeptProject {
    _dir: tempfile::TempDir,
    root: PathBuf,
    store: pushasks::Store,
}

impl KeptProject {
    /// The project before its first launch: nothing follows its asks yet.
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("project");
        std::fs::create_dir_all(&root).unwrap();
        Self {
            store: pushasks::Store::at(dir.path().join(pushasks::DIR)),
            root,
            _dir: dir,
        }
    }

    /// A launch that put back `open`, each a chat's lasting id and its session now.
    fn launched(&self, open: &[(&str, u32)]) -> Restored {
        restore_push_asks(&self.root, &self.store, &|| false, &|id| {
            open.iter()
                .find(|(chat, _)| *chat == id)
                .map(|(_, session)| *session)
        })
    }

    /// Chat `chat`, session `session`, pushes `branch`, which it has no record of: what git says.
    fn pushes(&self, chat: &str, session: u32, branch: &str) -> String {
        use crate::forge::proxy::{BranchAsk, ChatId};
        PushAsks {
            root: self.root.clone(),
            chat: chat.to_owned(),
            session: Box::new(move || Some(session)),
            owner_of: Box::new(|_, _, _| None),
        }
        .ask(&ChatId::new(chat), &[unowned(branch)])
        .expect("the chat is open")
    }

    /// The branches asked about, each with its chat's session.
    fn listed(&self) -> Vec<(u32, String)> {
        every(&self.root)
            .into_iter()
            .map(|one| match one.control {
                Control::LetChatPush { branch, .. } => (one.session, branch),
                other => panic!("a push ask, not {other:?}"),
            })
            .collect()
    }

    /// The branches the file says wait.
    fn on_disk(&self) -> Vec<String> {
        let kept = self.store.read(&self.root).expect("it reads");
        kept.waiting
            .into_iter()
            .map(|one| one.push.branch)
            .collect()
    }
}

impl Drop for KeptProject {
    fn drop(&mut self) {
        project_ended(&self.root);
    }
}

fn let_push(chat: &str, branch: &str) -> Control {
    Control::LetChatPush {
        chat: chat.to_owned(),
        host: "github.com".to_owned(),
        repo: "acme/app".to_owned(),
        repo_id: 41,
        branch: branch.to_owned(),
    }
}

/// What git's reason says, once, of an ask that was lost.
const WAS_LOST: &str = "was lost before anyone answered it";

/// #10435's second defect (R-275): in a project that keeps no file, an ask gone with the run was
/// raised again in the first one's very words.
#[test]
fn after_a_lost_push_ask_the_chat_s_next_push_says_once_that_the_earlier_ask_was_lost() {
    let project = KeptProject::new();
    let first = project.pushes("chat-1", 5, "theirs");
    assert!(!first.contains(WAS_LOST), "{first}");

    project_ended(&project.root);

    let again = project.pushes("chat-1", 5, "theirs");
    assert!(
        again.contains(&format!(
            "the earlier ask for theirs in acme/app {WAS_LOST}"
        )),
        "{again}"
    );
    assert!(
        again.contains("Let this chat push it is waiting in the window"),
        "{again}"
    );
    assert_eq!(project.pushes("chat-1", 5, "theirs"), first, "said once");
}

/// R-274, P-E1.
#[test]
fn a_push_ask_is_listed_after_a_relaunch_under_its_own_chat_and_never_the_one_with_its_number() {
    let project = KeptProject::new();
    project.launched(&[]);
    project.pushes("chat-1", 5, "theirs");
    let since = every(&project.root)[0].since;

    project_ended(&project.root);
    assert_eq!(project.on_disk(), ["theirs"], "a close writes nothing");
    assert!(project.listed().is_empty());

    // Another chat has session 5 now, and the one that asked has session 9.
    let restored = project.launched(&[("chat-2", 5), ("chat-1", 9)]);
    assert_eq!(restored, Restored::default());
    assert_eq!(project.listed(), [(9, "theirs".to_owned())]);
    assert_eq!(every(&project.root)[0].since, since, "as old as it was");
    // It is the ask the person may answer, and the chat is not told it was lost.
    let said = project.pushes("chat-1", 9, "theirs");
    assert!(!said.contains(WAS_LOST), "{said}");
    assert_eq!(project.listed().len(), 1);
    keep_push_blocked(&project.root, 9, &let_push("chat-1", "theirs")).expect("it waits");
}

/// R-124.
#[test]
fn a_push_ask_whose_chat_did_not_come_back_is_dropped_once_and_its_next_push_says_so() {
    let project = KeptProject::new();
    project.launched(&[]);
    project.pushes("chat-1", 5, "theirs");
    project_ended(&project.root);

    let restored = project.launched(&[("chat-2", 5)]);
    assert_eq!(restored.lost, [let_push("chat-1", "theirs")]);
    assert_eq!(restored.unread, None);
    assert!(project.listed().is_empty());
    assert!(
        project.on_disk().is_empty(),
        "the next launch loses it no more"
    );

    // Started again later in this run, the chat pushes the branch again.
    let said = project.pushes("chat-1", 6, "theirs");
    assert!(said.contains(WAS_LOST), "{said}");
}

/// R-250.
#[test]
fn a_keep_blocked_survives_a_relaunch_and_ends_with_its_chat() {
    let project = KeptProject::new();
    project.launched(&[]);
    project.pushes("chat-1", 5, "theirs");
    keep_push_blocked(&project.root, 5, &let_push("chat-1", "theirs")).expect("it waits");
    project_ended(&project.root);

    project.launched(&[("chat-1", 9)]);
    let said = project.pushes("chat-1", 9, "theirs");
    assert!(said.contains("the person kept theirs"), "{said}");
    assert!(project.listed().is_empty(), "and nobody is asked again");

    assert_eq!(forget(&project.root, 9), [], "it was answered, not lost");
    let kept = project.store.read(&project.root).expect("it reads");
    assert_eq!(kept, pushasks::Kept::default());
}

/// R-249.
#[test]
fn a_push_asks_file_that_does_not_read_is_answered_by_its_path_and_the_next_ask_is_kept() {
    let project = KeptProject::new();
    let file = project.store.file(&project.root);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "not json").unwrap();

    let restored = project.launched(&[("chat-1", 5)]);
    assert_eq!(restored.unread, Some(file));
    assert_eq!(restored.lost, []);

    project.pushes("chat-1", 5, "theirs");
    assert_eq!(project.on_disk(), ["theirs"]);
}

#[test]
fn nothing_is_written_before_the_launch_has_read_the_file_nor_read_where_the_project_ends() {
    let project = KeptProject::new();
    project.launched(&[]);
    project.pushes("chat-1", 5, "theirs");
    project_ended(&project.root);

    // A chat put back pushes before the asks are: what the file holds stands.
    project.pushes("chat-2", 6, "other");
    assert_eq!(project.on_disk(), ["theirs"]);
    // A quit that began meanwhile has taken the chats away: none of the asks is lost for it.
    let cut_short = restore_push_asks(&project.root, &project.store, &|| true, &|_| None);
    assert_eq!(cut_short, Restored::default());
    assert_eq!(project.on_disk(), ["theirs"]);

    // Then both wait, the older first, and both are kept.
    project.launched(&[("chat-1", 5), ("chat-2", 6)]);
    assert_eq!(
        project.listed(),
        [(5, "theirs".to_owned()), (6, "other".to_owned())]
    );
    assert_eq!(project.on_disk(), ["theirs", "other"]);
}

#[test]
fn a_push_ask_whose_file_cannot_be_written_is_raised_all_the_same() {
    let project = KeptProject::new();
    // A file where the store's folder should be.
    std::fs::write(project.root.parent().unwrap().join(pushasks::DIR), "").unwrap();
    // Unread too: there is a file where its folder should be.
    project.launched(&[]);

    let said = project.pushes("chat-1", 5, "theirs");
    assert!(said.contains("is waiting in the window"), "{said}");
    assert_eq!(project.listed(), [(5, "theirs".to_owned())]);
}

#[test]
fn a_chat_that_ends_answers_the_push_asks_lost_with_it_and_they_leave_the_file() {
    let project = KeptProject::new();
    project.launched(&[]);
    project.pushes("chat-1", 5, "theirs");
    project.pushes("chat-2", 6, "other");
    raise(&project.root, 5, trust_api());

    assert_eq!(
        forget(&project.root, 5),
        [let_push("chat-1", "theirs")],
        "its Trust this clone is no push ask"
    );
    assert_eq!(project.listed(), [(6, "other".to_owned())]);
    assert_eq!(project.on_disk(), ["other"]);
    let said = project.pushes("chat-1", 7, "theirs");
    assert!(said.contains(WAS_LOST), "{said}");
}

/// A restart in place is the same chat going on (R-122: only a real end ends its asks).
#[test]
fn a_chat_started_again_in_its_place_keeps_its_push_asks_and_what_was_kept_blocked() {
    let project = KeptProject::new();
    project.launched(&[]);
    project.pushes("chat-1", 5, "no");
    keep_push_blocked(&project.root, 5, &let_push("chat-1", "no")).expect("it waits");
    project.pushes("chat-1", 5, "theirs");

    followed(&project.root, 5, 8);
    assert_eq!(forget(&project.root, 5), [], "the old run's end loses none");

    assert_eq!(project.listed(), [(8, "theirs".to_owned())]);
    assert!(is_kept_blocked(&project.root, 8, &let_push("chat-1", "no")));
    assert_eq!(project.on_disk(), ["theirs"]);
}
