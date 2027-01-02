// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A task a chat asks for with no window there is decided in the home** (#2226).

use super::settles::on;
use super::*;
use crate::hookwire::DispatchAsk;

const ASKING: u32 = 3;

/// `[policy]`, with what a dispatch is judged by enforced and no profile to approve.
const ENFORCED: &str =
    "[policy]\ntemplate = \"open\"\ndispatch = \"enforce\"\nlimits = \"enforce\"\n";

/// A project of personas steward and devops with workspace site, whose policy the person accepted,
/// and its home, which no window holds now.
struct Project {
    home: Arc<dyn purlis_host::Decider>,
    dir: tempfile::TempDir,
    _config: OwnConfigHome,
}

impl Project {
    /// What this machine accepted is kept where the last one made looks: make each as it is used.
    fn new(settings: &str, chats: impl FnOnce(&Path) -> Vec<ChatFacts>) -> Self {
        let _config = OwnConfigHome::new();
        crate::secrets::seal::set_for_this_test(Some(vec![7; 32]));
        let dir = plane(settings);
        for persona in ["steward", "devops"] {
            let its = dir.path().join("personas").join(persona);
            std::fs::create_dir_all(&its).expect("a folder");
            let said = format!("---\nname: {persona}\n---\n\n# {persona}\n");
            std::fs::write(its.join("persona.md"), said).expect("a persona");
        }
        std::fs::create_dir_all(dir.path().join("workspaces/site")).expect("a workspace");
        press(dir.path(), &digest_of(dir.path())).expect("accepted");
        let home = a_home(dir.path(), chats(dir.path()));
        Self { home, dir, _config }
    }

    /// One whose chat 3 asks, and is all there is.
    fn of_one(settings: &str) -> Self {
        Self::new(settings, |root| vec![an_asker(root)])
    }

    /// Chat 3 dispatches `ask`, on a ticket of its own. None where that is left to a window.
    fn dispatches(&self, ask: DispatchAsk) -> Option<Answer> {
        let ticket = match on(&*self.home, 1, &Ask::Ticket { chat: ASKING })? {
            Answer::Ticket { ticket } => ticket,
            other => panic!("{other:?}"),
        };
        on(
            &*self.home,
            1,
            &Ask::Dispatch(Box::new(DispatchAsk { ticket, ..ask })),
        )
    }

    /// Why nothing was started for `ask`.
    fn refuses(&self, ask: DispatchAsk) -> String {
        match self.dispatches(ask) {
            Some(Answer::No { why }) => why,
            other => panic!("{other:?}"),
        }
    }

    /// What chat 3 is told of `ask`, with the board `asks` has.
    fn answers_with(&self, asks: &Asks, ask: DispatchAsk) -> String {
        let answers = |ask: &Ask| {
            let ask = serde_json::to_value(ask).expect("an ask");
            match self.home.decide(&ask, asks) {
                Decided::Answered(answer) => serde_json::from_value(answer).expect("an answer"),
                other => panic!("{other:?}"),
            }
        };
        let Answer::Ticket { ticket } = answers(&Ask::Ticket { chat: ASKING }) else {
            panic!("no ticket");
        };
        match answers(&Ask::Dispatch(Box::new(DispatchAsk { ticket, ..ask }))) {
            Answer::No { why } => why,
            other => panic!("{other:?}"),
        }
    }

    /// `ask` passed every check, and is told that a window starts it.
    #[track_caller]
    fn lets_through(&self, ask: DispatchAsk) {
        let why = self.refuses(ask);
        assert!(why.contains("a task is started from there"), "{why}");
    }

    #[track_caller]
    fn refuses_for(&self, ask: DispatchAsk, reason: &str) {
        let why = self.refuses(ask);
        assert!(why.contains(reason), "{why}");
    }
}

/// `chat`, whose window told all that its home decides a dispatch by.
pub(super) fn told_whole(root: &Path, chat: ChatFacts) -> ChatFacts {
    ChatFacts {
        as_asker: Some(Box::new(AsAsker {
            cwd: Some(root.join("workspaces/site")),
            profile: Some("claude".to_owned()),
            run: Some("01KDQ0000000000000000000RN".to_owned()),
            sandboxed: true,
            ..AsAsker::default()
        })),
        ..chat
    }
}

fn an_asker(root: &Path) -> ChatFacts {
    told_whole(root, a_chat(ASKING))
}

/// Task `chat` of chat 3, which owes its report.
fn its_task(root: &Path, chat: u32, name: &str) -> ChatFacts {
    let task = settles::a_task(Owed::Due);
    told_whole(
        root,
        ChatFacts {
            from: task.from,
            name: name.to_owned(),
            ..a_chat(chat)
        },
    )
}

pub(super) fn a_dispatch() -> DispatchAsk {
    DispatchAsk {
        chat: ASKING,
        to: None,
        name: "check prod".to_owned(),
        brief: "Is the rollout healthy?".to_owned(),
        profile: None,
        place: None,
        long: false,
        ticket: String::new(),
        runs_on: None,
        start: None,
    }
}

fn to_devops() -> DispatchAsk {
    DispatchAsk {
        to: Some("devops".to_owned()),
        ..a_dispatch()
    }
}

#[test]
fn a_task_of_the_chat_s_own_persona_is_let_through_with_no_window() {
    Project::of_one(ENFORCED).lets_through(a_dispatch());
}

#[test]
fn a_dispatch_is_the_window_s_while_one_is_there() {
    let project = Project::of_one(ENFORCED);
    project.home.held_by(WINDOW);
    assert_eq!(project.dispatches(a_dispatch()), None);
    project.home.let_go_by(WINDOW);
    project.lets_through(a_dispatch());
}

#[test]
fn a_ticket_of_the_home_starts_one_try_and_a_ticket_it_did_not_mint_none() {
    let project = Project::of_one(ENFORCED);
    let Some(Answer::Ticket { ticket }) = on(&*project.home, 1, &Ask::Ticket { chat: ASKING })
    else {
        panic!("no ticket");
    };
    let ask = |ticket: &str| {
        let ask = DispatchAsk {
            ticket: ticket.to_owned(),
            ..a_dispatch()
        };
        match on(&*project.home, 1, &Ask::Dispatch(Box::new(ask))) {
            Some(Answer::No { why }) => why.contains("a task is started from there"),
            other => panic!("{other:?}"),
        }
    };
    assert!(ask(&ticket));
    assert!(!ask(&ticket), "it was spent");
    assert!(!ask("another side's"));
}

#[test]
fn a_chat_the_home_was_not_told_enough_of_is_left_to_a_window() {
    let project = Project::new(ENFORCED, |_| vec![a_chat(ASKING)]);
    assert_eq!(project.dispatches(a_dispatch()), None);
    // As one it was told nothing of, in a home started again with no window.
    let started_again = Project::new(ENFORCED, |_| Vec::new());
    assert_eq!(started_again.dispatches(a_dispatch()), None);
}

#[test]
fn a_dispatch_that_cannot_be_counted_is_refused() {
    let not_told_of_one = Project::new(ENFORCED, |root| vec![an_asker(root), a_chat(5)]);
    not_told_of_one.refuses_for(a_dispatch(), "cannot be counted");

    let one_is_starting = Project::of_one(ENFORCED);
    tell(
        &*one_is_starting.home,
        Telling {
            project: Some(ProjectFacts {
                starting: vec![9],
                ..ProjectFacts::default()
            }),
            ..Telling::default()
        },
    );
    one_is_starting.refuses_for(a_dispatch(), "cannot be counted");
}

#[test]
fn a_chat_that_started_since_its_window_last_told_is_not_left_out_of_the_count() {
    let project = Project::of_one(ENFORCED);
    let tells = |chat| {
        let telling = Telling {
            chats: vec![told_whole(project.dir.path(), a_chat(chat))],
            ..Telling::default()
        };
        tell(&*project.home, telling);
    };
    // A new one, and another run of the one that asks: its window went before it told of either.
    for chat in [9, ASKING] {
        project.home.starts(chat);
        project.refuses_for(a_dispatch(), "cannot be counted");
        tells(chat);
        project.lets_through(a_dispatch());
    }
    project.home.starts(10);
    project.home.closed(10);
    project.lets_through(a_dispatch());
}

#[test]
fn a_chat_this_home_started_that_no_window_took_back_is_not_left_out_of_the_count() {
    let project = Project::of_one(ENFORCED);
    let root = project.dir.path();
    let at_home = crate::homechats::HomeChat {
        id: "01K6W0RKER000000000000000A".to_owned(),
        number: 8,
        run: None,
        began: true,
        shell: false,
        harness: Some("claude".to_owned()),
        profile: Some("claude".to_owned()),
        workspace: Some("site".to_owned()),
        persona: Some("steward".to_owned()),
        cwd: None,
        sandbox: Some(crate::homechats::Sandboxed::On),
        process: None,
        home: None,
        conversation: None,
        was: None,
        kept_by: None,
    };
    crate::homechats::starting(root, at_home.clone()).expect("kept");
    project.refuses_for(a_dispatch(), "cannot be counted");

    let taken_back = ChatFacts {
        id: Some(at_home.id),
        ..told_whole(root, a_chat(8))
    };
    tell(
        &*project.home,
        Telling {
            chats: vec![taken_back],
            ..Telling::default()
        },
    );
    project.lets_through(a_dispatch());

    // Which those are does not read.
    std::fs::write(crate::homechats::path(root), "{").expect("written");
    project.refuses_for(a_dispatch(), "cannot be counted");
}

#[test]
fn a_pair_the_policy_does_not_enforce_is_judged_as_its_window_judges_it() {
    for mode in ["off", "log"] {
        let settings =
            format!("[policy]\ntemplate = \"open\"\ndispatch = \"{mode}\"\nlimits = \"enforce\"\n");
        // A person is at the chat, and its window would ask them.
        Project::of_one(&settings).refuses_for(to_devops(), "needs a person's yes");
        // And would ask nobody of a pair the project denies.
        let denied = format!("{settings}[dispatch.denies]\nsteward = [\"devops\"]\n");
        let named = crate::dispatchgrant::Deny::Named;
        assert_eq!(
            Project::of_one(&denied).refuses(to_devops()),
            crate::dispatchgrant::denied_said("devops", named),
            "{mode}"
        );
    }
}

#[test]
fn a_home_that_cannot_check_what_the_person_accepted_starts_nothing_and_says_so() {
    let project = Project::of_one(ENFORCED);
    set_in_the_app_for_this_test(false);
    let why = project.refuses(a_dispatch());
    set_in_the_app_for_this_test(true);
    assert!(why.contains("cannot check what a person accepted"), "{why}");
}

#[test]
fn what_needs_the_person_s_yes_is_refused_and_asks_nobody() {
    let project = Project::of_one(ENFORCED);
    project.refuses_for(to_devops(), "needs a person's yes");
    // And again: nothing was kept of the first.
    project.refuses_for(to_devops(), "needs a person's yes");
}

#[test]
fn a_chat_nobody_is_at_is_refused_in_the_words_its_window_would_say() {
    let project = Project::new(ENFORCED, |root| {
        vec![ChatFacts {
            attendance: None,
            ..an_asker(root)
        }]
    });
    project.refuses_for(
        to_devops(),
        "no grant lets steward chats dispatch to devops",
    );
    project.lets_through(a_dispatch());
}

#[test]
fn a_persona_the_project_does_not_have_is_refused() {
    let project = Project::of_one(ENFORCED);
    let ask = DispatchAsk {
        to: Some("nobody".to_owned()),
        ..a_dispatch()
    };
    project.refuses_for(ask, "no persona 'nobody'");
}

#[test]
fn a_start_without_the_sandbox_is_passed_on_by_the_person_alone() {
    let unsandboxed = |root: &Path, from_a_phone: bool| {
        let mut chat = an_asker(root);
        let said = chat.as_asker.as_mut().expect("said");
        said.sandboxed = false;
        said.unsandboxed = true;
        said.from_a_phone = from_a_phone;
        vec![chat]
    };
    Project::new(ENFORCED, |root| unsandboxed(root, false))
        .refuses_for(a_dispatch(), "started without the sandbox");
    // One that came from a phone passes none on, and nobody is asked.
    Project::new(ENFORCED, |root| unsandboxed(root, true)).lets_through(a_dispatch());
}

#[test]
fn a_task_that_names_where_it_runs_or_would_run_on_a_pool_is_left_to_a_window() {
    let project = Project::of_one(ENFORCED);
    let named = DispatchAsk {
        runs_on: Some(crate::machine::StartChoice::ThisMachine.word()),
        ..a_dispatch()
    };
    project.refuses_for(named, "on a pool");

    let config = crate::sandbox::local::config_home().expect("a config home");
    crate::machine::update(&config, |store| {
        store.remember(project.dir.path(), 1);
        store
            .set_project_chats_run_on(project.dir.path(), Some("fast"))
            .expect("set");
    })
    .expect("written");
    project.refuses_for(a_dispatch(), "on a pool");
}

#[test]
fn a_task_whose_place_cannot_be_looked_up_is_not_taken_to_run_on_this_machine() {
    let project = Project::of_one(ENFORCED);
    let root = project.dir.path();
    let config = crate::sandbox::local::config_home().expect("a config home");
    let here = |config: Option<&Path>| {
        crate::decider::dispatches::is_on_this_machine(config, root, "site")
    };
    assert!(here(Some(&config)));
    assert!(!here(None));
}

#[test]
fn a_limit_the_home_can_count_holds_and_a_task_whose_chat_ended_is_not_counted() {
    let settings = format!("{ENFORCED}[dispatch]\nrunning-per-chat = 1\n");
    let project = Project::new(&settings, |root| {
        vec![an_asker(root), its_task(root, 7, "another")]
    });
    project.refuses_for(a_dispatch(), "running");

    let mut ended = Asks {
        connection: 1,
        ..Asks::default()
    };
    ended
        .board
        .opened(7, Some(crate::harness::Harness::ClaudeCode), None);
    ended.board.exited(7, Some(0));
    let why = project.answers_with(&ended, a_dispatch());
    assert!(why.contains("a task is started from there"), "{why}");
}

#[test]
fn a_limit_on_a_session_s_tokens_refuses_what_the_home_cannot_count() {
    let settings = format!("{ENFORCED}[dispatch]\ntokens-per-session = 1000000\n");
    Project::of_one(&settings).refuses_for(a_dispatch(), "limits the tokens");
}

#[test]
fn a_second_task_under_the_name_of_one_still_open_is_refused() {
    let project = Project::new(ENFORCED, |root| {
        vec![an_asker(root), its_task(root, 7, "check prod")]
    });
    let why = project.refuses(a_dispatch());
    assert!(why.contains("check prod") && why.contains('7'), "{why}");
}

#[test]
fn a_disk_is_short_until_the_first_task_that_waits_for_it_would_start() {
    let limits = crate::sweep::Limits::default();
    let size = 500_000_000_000;
    let on_disk = limits.on_disk(size);
    let room = |free, size| crate::diskwait::Room {
        device: 0,
        free,
        size,
    };
    let is_short = |free, size| crate::decider::dispatches::is_short(room(free, size));
    assert!(on_disk.floor < on_disk.resume());
    assert!(is_short(on_disk.floor, size), "others may wait there");
    assert!(is_short(on_disk.resume() - 1, size));
    assert!(!is_short(on_disk.resume(), size));
    // One whose size does not read holds no task.
    assert!(!is_short(0, 0));
}

/// Window [`WINDOW`] told of chat 7 and went; `another` took the project, told all it had without it, and
/// went too.
fn left_out_by_another_window(attended: bool) -> Project {
    let project = Project::new(ENFORCED, |root| {
        let mut seventh = its_task(root, 7, "another");
        if !attended {
            seventh.attendance = None;
        }
        vec![an_asker(root), seventh]
    });
    let another = WINDOW + 1;
    project.home.let_go_by(WINDOW);
    project.home.held_by(another);
    let telling = Telling {
        whole: true,
        chats: vec![an_asker(project.dir.path())],
        ..Telling::default()
    };
    tell_from(another, &*project.home, telling);
    project.home.let_go_by(another);
    project
}

#[test]
fn a_chat_a_window_did_not_put_back_before_it_went_is_not_left_out_of_the_count() {
    for attended in [true, false] {
        let project = left_out_by_another_window(attended);
        project.refuses_for(a_dispatch(), "cannot be counted");
        project.home.closed(7);
        project.lets_through(a_dispatch());
    }

    // Told of again, under the number it has now, by the window that had left it out.
    let project = left_out_by_another_window(true);
    let its = its_task(project.dir.path(), 7, "another");
    let tells = |one: ChatFacts| {
        let telling = Telling {
            chats: vec![one],
            ..Telling::default()
        };
        tell_from(WINDOW + 1, &*project.home, telling);
    };
    // Another chat has its number.
    let id = Some("01K6W0RKER000000000000000B".to_owned());
    tells(ChatFacts { id, ..its.clone() });
    project.refuses_for(a_dispatch(), "cannot be counted");
    tells(ChatFacts {
        chat: 12,
        ..its.clone()
    });
    project.lets_through(a_dispatch());

    // Or as the one that leaves its old number out tells of it.
    let project = Project::new(ENFORCED, |root| vec![an_asker(root), its.clone()]);
    let telling = Telling {
        whole: true,
        chats: vec![
            an_asker(project.dir.path()),
            ChatFacts {
                chat: 12,
                ..its.clone()
            },
        ],
        ..Telling::default()
    };
    tell(&*project.home, telling);
    project.lets_through(a_dispatch());
}

#[test]
fn a_chat_that_runs_and_no_window_told_of_is_not_left_out_of_the_count() {
    let project = Project::of_one(ENFORCED);
    let mut asks = Asks {
        connection: 1,
        ..Asks::default()
    };
    let harness = Some(crate::harness::Harness::ClaudeCode);
    asks.board.opened(ASKING, harness, None);
    asks.board.opened(9, harness, None);
    let why = project.answers_with(&asks, a_dispatch());
    assert!(why.contains("cannot be counted"), "{why}");
    asks.board.exited(9, Some(0));
    let why = project.answers_with(&asks, a_dispatch());
    assert!(why.contains("a task is started from there"), "{why}");
}

fn grants_devops(root: &Path, within: &crate::dispatchwithin::Within) {
    let pair = crate::dispatchgrant::Pair::new("steward", "devops").expect("a pair");
    crate::dispatchwithin::grant_yours(root, &pair, within).expect("granted");
}

/// Chat 3, with nobody at it.
fn with_nobody_there(root: &Path) -> Vec<ChatFacts> {
    vec![ChatFacts {
        attendance: None,
        ..an_asker(root)
    }]
}

/// The chat that asks, with a person at it and with nobody.
const ATTENDED_OR_NOT: [fn(&Path) -> Vec<ChatFacts>; 2] =
    [|root| vec![an_asker(root)], with_nobody_there];

#[test]
fn a_grant_that_stands_lets_another_persona_through() {
    use crate::dispatchwithin::Within;

    for chats in ATTENDED_OR_NOT {
        let project = Project::new(ENFORCED, chats);
        grants_devops(project.dir.path(), &Within::Any);
        project.lets_through(to_devops());
    }
}

#[test]
fn a_grant_limited_to_a_workspace_counts_for_a_task_there_alone() {
    use crate::dispatchwithin::Within;

    let project = Project::of_one(ENFORCED);
    let root = project.dir.path();
    std::fs::create_dir_all(root.join("workspaces/other")).expect("a workspace");
    grants_devops(root, &Within::Workspace("other".to_owned()));
    project.refuses_for(to_devops(), "needs a person's yes");
    grants_devops(root, &Within::Workspace("site".to_owned()));
    project.lets_through(to_devops());
}

#[test]
fn a_pair_the_person_never_allows_is_refused_whatever_is_granted_and_enforced() {
    for mode in ["enforce", "log", "off"] {
        let settings =
            format!("[policy]\ntemplate = \"open\"\ndispatch = \"{mode}\"\nlimits = \"enforce\"\n");
        for chats in ATTENDED_OR_NOT {
            let project = Project::new(&settings, chats);
            let root = project.dir.path();
            grants_devops(root, &crate::dispatchwithin::Within::Any);
            let pair = crate::dispatchgrant::Pair::new("steward", "devops").expect("a pair");
            crate::dispatchgrant::never(root, &pair).expect("kept");
            assert_eq!(
                project.refuses(to_devops()),
                crate::dispatchgrant::never_said("steward", "devops"),
                "{mode}"
            );
        }
    }
}

#[test]
fn a_persona_that_went_and_came_back_as_another_has_no_grant_of_the_one_before() {
    let project = Project::of_one(ENFORCED);
    let root = project.dir.path();
    let its = root.join("personas/devops");
    let was = std::fs::read_to_string(its.join("persona.md")).expect("a persona");
    let writes = |said: &str| {
        std::fs::create_dir_all(&its).expect("a folder");
        std::fs::write(its.join("persona.md"), said).expect("a persona");
    };
    grants_devops(root, &crate::dispatchwithin::Within::Any);
    project.lets_through(to_devops());

    // A dispatch is decided here while it is gone, and none by a window.
    std::fs::remove_dir_all(&its).expect("removed");
    project.lets_through(a_dispatch());
    writes(&format!("{was}\nAnother one.\n"));
    project.refuses_for(to_devops(), "needs a person's yes");
    // And again: what was seen of it is still so.
    project.refuses_for(to_devops(), "needs a person's yes");

    // The same one is no other.
    writes(&was);
    project.lets_through(to_devops());
}

#[test]
fn a_chat_that_runs_on_another_chat_s_grants_starts_nothing() {
    for attendance in [a_chat(ASKING).attendance, None] {
        let project = Project::new(ENFORCED, |root| {
            let mut chat = an_asker(root);
            chat.attendance = attendance;
            let said = chat.as_asker.as_mut().expect("said");
            said.held = Some(crate::reopen::HeldGrants {
                persona: Some("steward".to_owned()),
            });
            vec![chat]
        });
        grants_devops(project.dir.path(), &crate::dispatchwithin::Within::Any);
        for ask in [a_dispatch(), to_devops()] {
            assert_eq!(
                project.refuses(ask),
                crate::dispatchdecision::Refused::Held.say()
            );
        }
    }
}

/// [`to_devops`], to work in workspace `other`.
fn into_other() -> DispatchAsk {
    DispatchAsk {
        place: Some("workspace:other".to_owned()),
        ..to_devops()
    }
}

#[test]
fn a_chat_nobody_is_at_crosses_into_another_workspace_by_a_grant_alone() {
    let project = Project::new(ENFORCED, with_nobody_there);
    let root = project.dir.path();
    std::fs::create_dir_all(root.join("workspaces/other")).expect("a workspace");
    let crosses = crate::dispatchplace::Refused::NobodyToAsk {
        workspace: "other".to_owned(),
        asking: Some("steward".to_owned()),
        target: Some("devops".to_owned()),
    };
    assert_eq!(project.refuses(into_other()), crosses.say());
    grants_devops(root, &crate::dispatchwithin::Within::Any);
    project.lets_through(into_other());
}

/// The project's default persona is another one by the time the crossing rule is asked.
#[test]
fn the_crossing_rule_goes_by_the_persona_the_chat_s_grants_are_judged_by() {
    use crate::dispatchroad::{self, AskingChat, Asks as Asked, NotReady};

    let settings = format!("{ENFORCED}[persona]\ndefault = \"steward\"\n");
    let project = Project::of_one(&settings);
    let root = project.dir.path();
    std::fs::create_dir_all(root.join("workspaces/other")).expect("a workspace");
    let chat = crate::reopen::Chat {
        cwd: Some(root.join("workspaces/site")),
        profile: Some("claude".to_owned()),
        ..crate::reopen::Chat::default()
    };
    let ask = into_other();
    let asks = Asked {
        chat: ASKING,
        to: ask.to.as_deref(),
        name: &ask.name,
        brief: &ask.brief,
        profile: None,
        place: ask.place.as_deref(),
        by: crate::dispatchdecision::By::Chat,
        moved: None,
        long: false,
    };
    let who = AskingChat {
        chat: &chat,
        name: "chat 3",
        attended: &|| Attendance::Unattended,
        sandboxed: false,
        // As it was read, and as its grants are judged: to its own persona, which needs none.
        runs_with: Some("devops"),
        config_root: None,
    };
    let ready = dispatchroad::ready(root, &asks, &who, &|_| Ok(()));
    assert!(
        matches!(&ready, Err(NotReady::Crosses { workspace, .. }) if workspace == "other"),
        "it may not stand aside: {:?}",
        ready.err()
    );
}

#[test]
fn a_chat_nobody_is_at_needs_no_grant_where_the_policy_enforces_none() {
    for mode in ["log", "off"] {
        let settings =
            format!("[policy]\ntemplate = \"open\"\ndispatch = \"{mode}\"\nlimits = \"enforce\"\n");
        Project::new(&settings, with_nobody_there).lets_through(to_devops());
    }
}
