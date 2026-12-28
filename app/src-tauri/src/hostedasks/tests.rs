// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::collections::VecDeque;
use std::time::Instant;

use purlis_core::askshown::masked_for_a_client;
use purlis_core::harness::hooked::HookAsks;
use purlis_session_protocol::asks::{AskAnswered, AskDigest};

use super::*;

/// A window that shows the asks it is given, and keeps each answer it carries out.
#[derive(Clone, Default)]
struct Shows {
    asks: Arc<Mutex<Vec<AskShown>>>,
    carried: Arc<Mutex<Vec<String>>>,
}

impl AsksHere for Shows {
    fn shown(&self) -> Option<Vec<AskShown>> {
        Some(self.asks.lock().unwrap().clone())
    }

    fn carry(&self, answer: &AnswerToCarry) -> AskOutcome {
        self.carried.lock().unwrap().push(answer.answer.clone());
        AskOutcome::Done {}
    }
}

/// A host that answers each command with the next of its answers, and keeps what it was sent.
#[derive(Clone)]
struct Scripted {
    holds_asks: bool,
    answers: Arc<Mutex<VecDeque<Result<Answer, session::Refusal>>>>,
    sent: Arc<Mutex<Vec<Command>>>,
}

impl Scripted {
    fn new(answers: Vec<Result<Answer, session::Refusal>>) -> Self {
        Self {
            holds_asks: true,
            answers: Arc::new(Mutex::new(answers.into())),
            sent: Arc::default(),
        }
    }

    fn sent(&self) -> Vec<Command> {
        self.sent.lock().unwrap().clone()
    }
}

impl Host for Scripted {
    fn project(&self) -> &str {
        "P"
    }

    fn holds_asks(&self) -> bool {
        self.holds_asks
    }

    fn call(&self, command: Command, _within: Duration) -> Result<Answer, session::Refusal> {
        self.sent.lock().unwrap().push(command);
        self.answers.lock().unwrap().pop_front().expect("an answer")
    }
}

fn an_ask() -> AskShown {
    AskShown {
        ask: "A".into(),
        chat: 3,
        chain: Vec::new(),
        says: "Run a command: ls".into(),
        choices: Vec::new(),
        risk: None,
        since: None,
        expires: None,
        timed_out: None,
        elicits_a_secret: false,
    }
}

fn held() -> Result<Answer, session::Refusal> {
    Ok(Answer::AsksHeld(AsksNowHeld {
        store: "S".into(),
        now: 1_797_500_001,
        asks: vec![AskDigest {
            ask: "A".into(),
            digest: "D".into(),
        }],
    }))
}

fn came_to(outcome: AskOutcome) -> Result<Answer, session::Refusal> {
    Ok(Answer::AskAnswered(Box::new(AskAnswered::from(outcome))))
}

fn refused(code: &str) -> Result<Answer, session::Refusal> {
    Err(session::Refusal {
        code: code.into(),
        why: "no".into(),
        data: None,
    })
}

fn showing(asks: Vec<AskShown>) -> AsksInTheHost {
    shown_by(&Shows {
        asks: Arc::new(Mutex::new(asks)),
        ..Shows::default()
    })
}

fn shown_by(window: &Shows) -> AsksInTheHost {
    let in_the_host = AsksInTheHost::default();
    in_the_host.kept_by(Arc::new(window.clone()));
    in_the_host
}

/// The answer `answer` to ask `A`, taken from `by` on the ask of digest `digest`.
fn to_carry(answer: &str, by: &str, digest: &str) -> AnswerToCarry {
    AnswerToCarry {
        question: 1,
        project: "P".into(),
        chat: 3,
        ask: "A".into(),
        digest: digest.into(),
        answer: answer.into(),
        by: by.into(),
    }
}

#[test]
fn the_windows_answer_goes_through_the_host_with_the_digest_the_host_gave() {
    let host = Scripted::new(vec![held(), came_to(AskOutcome::Done {})]);

    let answered = showing(vec![an_ask()]).answer(|| Some(host.clone()), 3, "A", "allow");

    assert_eq!(answered, Some(Ok(())));
    let sent = host.sent();
    let Command::Answer {
        chat,
        ask,
        answer,
        once: Some(once),
    } = &sent[1]
    else {
        panic!("{sent:?}")
    };
    assert_eq!(
        (chat.as_str(), ask.as_str(), answer.as_str()),
        ("3", "A", "allow")
    );
    assert_eq!((once.store.as_str(), once.digest.as_str()), ("S", "D"));
    assert_eq!(once.seen_at, 1_797_500_001, "the host's time, not its own");
}

#[test]
fn an_answer_that_came_second_says_who_answered_first() {
    let host = Scripted::new(vec![
        held(),
        came_to(AskOutcome::AnsweredElsewhere {
            by: "approval".into(),
        }),
    ]);

    let answered = showing(vec![an_ask()]).answer(|| Some(host), 3, "A", "allow");

    assert_eq!(
        answered,
        Some(Err(
            "This ask was answered first from another client, so your answer was not used."
                .to_owned()
        ))
    );
}

#[test]
fn the_window_answers_its_chats_ask_itself_where_no_host_holds_it() {
    let asks = || showing(vec![an_ask()]);
    let older = Scripted {
        holds_asks: false,
        ..Scripted::new(Vec::new())
    };
    assert_eq!(asks().answer(|| Some(older), 3, "A", "allow"), None);
    assert_eq!(asks().answer(|| None::<Scripted>, 3, "A", "allow"), None);
    let too_many = Scripted::new(vec![refused(session::TOO_LARGE)]);
    assert_eq!(asks().answer(|| Some(too_many), 3, "A", "allow"), None);
    let another = Scripted::new(vec![held()]);
    assert_eq!(asks().answer(|| Some(another), 3, "B", "allow"), None);
}

#[test]
fn an_answer_the_host_does_not_speak_of_in_time_is_given_by_the_window_itself() {
    let host = Scripted::new(vec![held(), refused("")]);

    let answered = showing(vec![an_ask()]).answer(|| Some(host), 3, "A", "allow");

    assert_eq!(answered, None);
}

/// A host that has the window carry its answer out, and then never says what it came to.
struct CarriesAndGoesQuiet<'a>(&'a AsksInTheHost);

impl Host for CarriesAndGoesQuiet<'_> {
    fn project(&self) -> &str {
        "P"
    }

    fn holds_asks(&self) -> bool {
        true
    }

    fn call(&self, command: Command, _within: Duration) -> Result<Answer, session::Refusal> {
        match command {
            Command::HoldAsks { .. } => held(),
            _ => {
                self.0.carry(&to_carry("allow", "local-ui", "D"));
                refused("")
            }
        }
    }
}

#[test]
fn an_answer_the_window_carried_out_for_a_host_that_goes_quiet_is_not_given_twice() {
    let window = Shows::default();
    window.asks.lock().unwrap().push(an_ask());
    let asks = shown_by(&window);

    let answered = asks.answer(|| Some(CarriesAndGoesQuiet(&asks)), 3, "A", "allow");

    assert_eq!(answered, Some(Ok(())));
    assert_eq!(*window.carried.lock().unwrap(), ["allow"]);
}

#[test]
fn an_answer_is_carried_out_only_on_the_ask_whose_digest_it_names() {
    let window = Shows::default();
    window.asks.lock().unwrap().push(an_ask());
    let asks = shown_by(&window);
    asks.give(|| Some(Scripted::new(vec![held()])));
    let changed = AskOutcome::Changed { ask: None };

    assert_eq!(asks.carry(&to_carry("allow", "approval", "E")), changed);
    assert!(window.carried.lock().unwrap().is_empty());
    assert_eq!(
        asks.carry(&to_carry("allow", "approval", "D")),
        AskOutcome::Done {}
    );

    // It shows something else since, which the host was not given yet.
    window.asks.lock().unwrap()[0].says = "Run a command: rm".into();
    assert_eq!(asks.carry(&to_carry("allow", "approval", "D")), changed);
    window.asks.lock().unwrap().clear();
    assert_eq!(
        asks.carry(&to_carry("allow", "approval", "D")),
        AskOutcome::Gone {}
    );
    assert_eq!(window.carried.lock().unwrap().len(), 1);
}

#[test]
fn an_ask_whose_wait_ended_since_is_still_the_ask_the_host_was_given() {
    let window = Shows::default();
    window.asks.lock().unwrap().push(an_ask());
    let asks = shown_by(&window);
    asks.give(|| Some(Scripted::new(vec![held()])));

    window.asks.lock().unwrap()[0].timed_out = Some(5);

    assert_eq!(
        asks.carry(&to_carry("allow", "approval", "D")),
        AskOutcome::Done {}
    );
}

#[test]
fn an_outcome_of_a_later_host_is_told_by_its_class() {
    let told = |class| {
        said(AskAnswered {
            class,
            outcome: AskOutcome::Unknown {},
        })
    };

    assert_eq!(told(OutcomeClass::Done), Ok(()));
    assert!(told(OutcomeClass::NothingDone).is_err());
    assert_eq!(told(OutcomeClass::NotKnown), Err(NOT_KNOWN.to_owned()));
}

#[test]
fn a_project_with_no_ask_and_none_given_before_asks_nothing_of_the_host() {
    let asks = showing(Vec::new());
    assert!(matches!(
        asks.give(|| -> Option<Scripted> { panic!("the host was reached") }),
        Giving::NotHeld
    ));
}

fn raised(payload: serde_json::Value) -> Vec<AskShown> {
    shown(&holding(&payload), Instant::now(), &nobody, &known)
}

/// Who asks, where a test asks nothing of it.
fn nobody(_: u32) -> Vec<String> {
    Vec::new()
}

/// No chat may repeat what the masks do not know.
fn known(_: u32) -> bool {
    false
}

/// Chat 3's hooks, holding the one ask `payload` is.
fn holding(payload: &serde_json::Value) -> HookAsks {
    let hooks = HookAsks::new(Arc::new(purlis_core::harness::asks::Asks::new()));
    let now = Instant::now();
    hooks
        .raise(
            "3",
            purlis_core::harness::hooked::Source::ClaudeCode,
            payload,
            now,
        )
        .expect("held");
    hooks
}

fn bash(command: &str) -> serde_json::Value {
    serde_json::json!({
        "hook_event_name": "PermissionRequest",
        "tool_name": "Bash",
        "tool_input": {"command": command},
    })
}

fn allows_outside_the_window(ask: &AskShown) -> bool {
    ask.choices
        .iter()
        .any(|choice| choice.allows && !choice.in_the_window)
}

#[test]
fn a_command_shown_whole_may_be_allowed_by_another_client() {
    let asks = raised(bash("ls -la"));

    assert_eq!(asks[0].chat, 3);
    assert_eq!(asks[0].says, "Run a command: ls -la");
    assert!(allows_outside_the_window(&asks[0]), "{:?}", asks[0]);
}

#[test]
fn what_is_not_shown_whole_is_allowed_in_the_window_alone_and_denied_anywhere() {
    for payload in [
        bash("ls\nrm -rf x"),
        bash(&format!("echo {}", "x".repeat(400))),
        bash("echo a\u{200B}b"),
        serde_json::json!({
            "hook_event_name": "PermissionRequest",
            "tool_name": "Write",
            "tool_input": {"file_path": "/w/a.txt", "content": "a"},
        }),
    ] {
        let asks = raised(payload);
        assert!(!allows_outside_the_window(&asks[0]), "{:?}", asks[0]);
        assert!(
            asks[0]
                .choices
                .iter()
                .any(|choice| !choice.allows && !choice.in_the_window),
            "{:?}",
            asks[0]
        );
    }
}

#[test]
fn an_ask_that_holds_a_value_a_chat_told_is_masked_for_a_client_and_allowed_in_the_window_alone() {
    // Built from parts so no line of this file holds the value whole.
    let value = format!("{}-{}", "Vb6ask", "told-by-its-chat");
    let (hooks, now) = (holding(&bash(&format!("echo {value}"))), Instant::now());
    let before = shown(&hooks, now, &nobody, &known).remove(0);
    assert_eq!(before.says, format!("Run a command: echo {value}"));
    assert!(allows_outside_the_window(&before));

    let teller = seen::Teller::default();
    assert_eq!(teller.tell(&value), Ok(()));

    let ask = shown(&hooks, now, &nobody, &known).remove(0);
    assert_eq!(ask.says, "Run a command: echo ***");
    assert!(!allows_outside_the_window(&ask), "{ask:?}");
    for choice in &ask.choices {
        let answer = AnswerToCarry {
            ask: ask.ask.clone(),
            ..to_carry(&choice.id, "phone:01M82PHONE", "D")
        };
        assert_eq!(
            may_carry(&hooks, now, &answer, &known).is_ok(),
            !choice.in_the_window,
            "{choice:?}"
        );
    }
    assert!(ask.choices.iter().any(|choice| !choice.in_the_window));
    // The window draws the ask as it did.
    let drawn = crate::asking::permission(hooks.pending(now).remove(0)).expect("a chat's");
    assert_eq!(drawn.says, before.says);
}

#[test]
fn an_ask_of_a_chat_from_before_what_is_known_is_a_mask_and_allowed_in_the_window_alone() {
    use purlis_core::harness::{asked, asks::Asks};
    let command = "echo Jw4-a-value-no-mask-knows";
    let labelled = asked::opencode_permission(&serde_json::json!({
        "permission": "bash", "patterns": [command], "always": [command],
    }));
    let (asks, now) = (Arc::new(Asks::new()), Instant::now());
    asks.raise("3", labelled, now);
    let hooks = HookAsks::new(asks);
    let from_before = |chat: u32| chat == 3;
    let before = shown(&hooks, now, &nobody, &known).remove(0);
    let said = |ask: &AskShown| {
        let labels = ask.choices.iter().map(|choice| choice.label.clone());
        std::iter::once(ask.says.clone())
            .chain(labels)
            .collect::<Vec<_>>()
    };
    let holding_it = |ask: &AskShown| said(ask).iter().filter(|one| one.contains("Jw4")).count();
    assert_eq!(holding_it(&before), 2, "its line and a label: {before:?}");
    assert!(allows_outside_the_window(&before));

    let ask = shown(&hooks, now, &nobody, &from_before).remove(0);

    assert_eq!(ask.says, "***");
    assert_eq!(holding_it(&ask), 0, "{ask:?}");
    assert!(!allows_outside_the_window(&ask), "{ask:?}");
    let drawn = |ask: &AskShown| {
        let ids = ask.choices.iter().map(|choice| choice.id.clone());
        ids.collect::<Vec<_>>()
    };
    assert_eq!(drawn(&ask), drawn(&before));
    for choice in &ask.choices {
        let answer = AnswerToCarry {
            ask: ask.ask.clone(),
            ..to_carry(&choice.id, "phone:01M82PHONE", "D")
        };
        assert_eq!(
            may_carry(&hooks, now, &answer, &from_before).is_ok(),
            !choice.allows,
            "{choice:?}"
        );
    }
    assert!(ask.choices.iter().any(|choice| !choice.allows));
}

#[test]
fn a_line_cut_in_a_told_value_or_laid_out_anew_is_a_mask_alone_for_a_client() {
    let teller = seen::Teller::default();
    let short = "Gq2 cut\nin 9";
    assert_eq!(teller.tell(short), Ok(()));
    assert_eq!(
        masked_for_a_client("echo Gq2 c…", &format!("echo {short}")),
        "***"
    );
    let anew = "echo Gq2 cut in 9 now";
    assert_eq!(
        masked_for_a_client(anew, &format!("echo {short} now")),
        "***"
    );
    assert_eq!(
        masked_for_a_client("echo Gq2…", "echo Gq2 and more"),
        "echo Gq2…"
    );
}

#[test]
fn a_told_value_of_long_and_short_lines_is_a_mask_alone_for_a_client_however_it_is_written() {
    let teller = seen::Teller::default();
    // One long line and one short.
    let value = "user=admin-long-name-Yd3\npass=Yd3short";
    assert_eq!(teller.tell(value), Ok(()));
    for command in [
        format!("echo '{value}'"),
        format!("printf '{}'", value.replace('\n', "\\n")),
        format!(
            "echo '{}'{}'{value}'",
            value.replace('\n', " "),
            " ".repeat(9000)
        ),
    ] {
        let hooks = holding(&bash(&command));
        let ask = shown(&hooks, Instant::now(), &nobody, &known).remove(0);
        assert_eq!(ask.says, "***", "{command:?}");
        assert!(!allows_outside_the_window(&ask), "{ask:?}");
    }
    // A tool's input is written as JSON, with its line ends as escapes.
    let asks = raised(serde_json::json!({
        "hook_event_name": "PermissionRequest",
        "tool_name": "mcp__notes__add",
        "tool_input": {"text": value},
    }));
    assert_eq!(asks[0].says, "***");
    // What the value does not stand in is shown as it is.
    let asks = raised(bash("echo 'one\ntwo'"));
    assert_eq!(asks[0].says, "Run a command: echo 'one two'");
}

#[test]
fn a_title_or_a_label_cut_in_a_told_value_is_a_mask_alone_for_a_client() {
    use purlis_core::harness::{asked, asks::Asks, model::Ask};
    let held = |ask: Ask| {
        let (asks, now) = (Arc::new(Asks::new()), Instant::now());
        asks.raise("3", ask, now);
        shown(&HookAsks::new(asks), now, &nobody, &known).remove(0)
    };
    let value = format!("{}-{}", "Zt5title", "told-by-its-chat");
    let long = format!("{} {value}", "a".repeat(180));
    // An agent's own title, which nothing else of the ask repeats.
    let titled = asked::acp_request_permission(&serde_json::json!({
        "sessionId": "s1",
        "toolCall": {"toolCallId": "c1", "title": long, "kind": "other"},
        "options": [{"optionId": "a", "name": "Allow", "kind": "allow_once"}],
    }));
    let labelled = asked::opencode_permission(&serde_json::json!({
        "permission": "bash", "patterns": [long], "always": [long],
    }));
    let always = |ask: &AskShown| {
        let mut choices = ask.choices.iter().filter(|choice| choice.id == "always");
        choices.next().expect("it is offered").label.clone()
    };
    assert!(held(titled.clone()).says.contains("a Zt5title"));
    assert!(always(&held(labelled.clone())).contains("a Zt5"));

    let teller = seen::Teller::default();
    assert_eq!(teller.tell(&value), Ok(()));

    assert_eq!(held(titled).says, "***");
    assert_eq!(always(&held(labelled)), "***");
}

#[test]
fn the_host_is_given_the_asks_again_as_a_chat_tells_a_value() {
    let host = Scripted::new((0..20).map(|_| held()).collect());
    let asks = Arc::new(showing(vec![an_ask()]));
    let given = host.clone();
    asks.moved(move |_| Some(given.clone()), |_| None::<Scripted>);
    let until = Instant::now() + Duration::from_secs(20);
    while host.sent().is_empty() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(5));
    }
    // Let the first list be the last one asked for so far.
    std::thread::sleep(Duration::from_millis(50));
    let before = host.sent().len();
    assert!(before > 0, "it was given them once");

    let teller = seen::Teller::default();
    assert_eq!(teller.tell("Kp7-told-as-an-ask-waits"), Ok(()));

    while host.sent().len() == before && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(host.sent().len() > before, "it was given them again");
}

#[test]
fn an_ask_given_again_later_is_the_same_ask() {
    let (hooks, now) = (holding(&bash("ls")), Instant::now());

    assert_eq!(
        shown(&hooks, now, &nobody, &known),
        shown(&hooks, now + Duration::from_secs(2), &nobody, &known)
    );
}

/// A window that ends each answer it carries out as this.
struct Says(AskOutcome);

impl AsksHere for Says {
    fn shown(&self) -> Option<Vec<AskShown>> {
        Some(vec![an_ask()])
    }

    fn carry(&self, _answer: &AnswerToCarry) -> AskOutcome {
        self.0.clone()
    }
}

#[test]
fn what_this_window_says_of_an_answer_is_written_out_inertly() {
    let words = || "no\u{202E}\nmore".to_owned();
    for outcome in [
        AskOutcome::Refused { why: words() },
        AskOutcome::AnsweredElsewhere { by: words() },
    ] {
        let asks = AsksInTheHost::default();
        asks.kept_by(Arc::new(Says(outcome)));
        let _ = asks.give(|| Some(Scripted::new(vec![held()])));

        let (AskOutcome::Refused { why: said } | AskOutcome::AnsweredElsewhere { by: said }) =
            asks.carry(&to_carry("allow", "approval", "D"))
        else {
            panic!("another outcome")
        };

        assert!(said.starts_with("no") && said.ends_with("more"), "{said}");
        assert!(!said.contains(['\u{202E}', '\n']), "{said}");
    }
}

#[test]
fn an_ask_says_who_asks_and_each_choice_is_drawn_inertly() {
    let hooks = holding(&bash("ls"));
    let mut raised = hooks.pending(Instant::now()).remove(0);
    raised.ask.options[0].label = "Allow\u{202E} once\nmore".into();

    let chain = |chat: u32| vec!["plan".into(), format!("fix\u{202E} login {chat}")];
    let shown = one(raised, false, &chain, &known).expect("a chat of the project");

    assert_eq!(shown.chain[0], "plan");
    assert!(shown.chain[1].ends_with("login 3"), "{:?}", shown.chain);
    for said in [&shown.chain[1], &shown.choices[0].label] {
        assert!(!said.contains(['\u{202E}', '\n']), "{said}");
    }
}

#[test]
fn an_answer_from_another_client_is_carried_out_only_where_that_client_is_offered_it() {
    for payload in [bash("ls -la"), bash("ls\nrm -rf x")] {
        let (hooks, now) = (holding(&payload), Instant::now());
        let ask = shown(&hooks, now, &nobody, &known).remove(0);
        for choice in &ask.choices {
            let from = |by: &str| {
                let answer = AnswerToCarry {
                    ask: ask.ask.clone(),
                    ..to_carry(&choice.id, by, "D")
                };
                may_carry(&hooks, now, &answer, &known)
            };

            assert_eq!(from("local-ui"), Ok(()), "{choice:?}");
            assert_eq!(
                from("approval").is_ok(),
                !choice.in_the_window,
                "{choice:?}"
            );
            assert_eq!(
                from("phone:01M82PHONE").is_ok(),
                !choice.in_the_window,
                "{choice:?}"
            );
        }
        let unoffered = AnswerToCarry {
            ask: ask.ask.clone(),
            ..to_carry("another", "approval", "D")
        };
        assert!(may_carry(&hooks, now, &unoffered, &known).is_err());
    }
}

#[test]
fn only_a_scope_that_answers_asks_is_an_answerer() {
    assert!(answerer("local-ui").is_some());
    assert!(answerer("approval").is_some());
    assert!(answerer("phone:01M82PHONE").is_some());
    assert_eq!(named("phone:01M82PHONE"), "a paired phone");
    for other in [
        "terminal",
        "fleet-mcp",
        "remote-link",
        "editor",
        "a phone",
        // Only a phone has an id behind its word.
        "local-ui:01M82PHONE",
    ] {
        assert!(answerer(other).is_none(), "{other}");
    }
}

/// What the window says a start for a phone came to.
fn a_start_ended(question: u64) -> Command {
    Command::PhoneStarted {
        question,
        action: format!("action {question}"),
        outcome: AskOutcome::Done {},
        chat: Some(9),
    }
}

#[test]
fn what_a_start_for_a_phone_came_to_is_said_on_the_next_link_until_the_host_answers_it() {
    let asks = showing(Vec::new());
    asks.says_later(a_start_ended(1));
    asks.says_later(a_start_ended(2));

    asks.says_what_was_unsaid(|| None::<Scripted>);
    let quiet = Scripted::new(vec![refused(""), refused("unknown_command")]);
    asks.says_what_was_unsaid(|| Some(quiet.clone()));
    let answers = Scripted::new(vec![Ok(Answer::Done)]);
    asks.says_what_was_unsaid(|| Some(answers.clone()));
    asks.says_what_was_unsaid(|| -> Option<Scripted> { panic!("nothing is left to say") });

    assert_eq!(quiet.sent(), [a_start_ended(1), a_start_ended(2)]);
    assert_eq!(answers.sent(), [a_start_ended(1)], "the one not answered");
}
