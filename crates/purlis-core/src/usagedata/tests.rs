// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

#[test]
fn the_main_version_is_the_number_a_version_starts_with() {
    assert_eq!(main_number("26.1.2</string>"), Some(26));
    assert_eq!(main_number("26</string>"), Some(26));
    assert_eq!(main_number("7.0.0-43-generic\n"), Some(7));
    assert_eq!(main_number("rolling"), None);
}

#[test]
fn a_build_made_by_hand_says_nothing_of_itself_and_has_no_recipient() {
    // A test's build is one: its profile is no release workflow's.
    assert_eq!(about(), None);
    assert!(this_build().is_none());
    // Nor would a key make it one.
    assert!(made_with(Some(A_KEY), about(), false).is_none());
}

/// Made up: no project has it.
const A_KEY: &str = "phc_MADE_UP_FOR_A_TEST";

/// What a build of `channel` says of itself.
fn released(channel: Channel) -> About {
    About {
        version: "0.5.2".parse().expect("a version"),
        channel,
        os: Os::Macos,
        os_version: Some(26),
        device: Device::Computer,
        internal: false,
    }
}

#[test]
fn a_release_build_that_was_given_a_key_has_the_one_recipient_and_says_its_channel() {
    for (channel, said) in [
        (Channel::Stable, r#""channel":"stable""#),
        (Channel::Dev, r#""channel":"dev""#),
    ] {
        let sending = made_with(Some(A_KEY), Some(released(channel)), false).expect("it can send");
        assert_eq!(
            sending.build.recipient.terms(),
            purlis_usage_data::posthog::TERMS
        );
        let home = tempfile::tempdir().expect("a folder");
        let data = open(home.path(), Some(sending.build), false).expect("it opens");
        data.say_yes(&[], Timestamp::now()).expect("a yes is kept");
        data.record(
            Fact::milestone(Milestone::FirstChatAnswered),
            Timestamp::now(),
        )
        .expect("it is kept");
        let waiting = data.standing(Timestamp::now()).expect("it reads").waiting;
        assert!(waiting.expect("it waits").contains(said), "{said}");
    }
}

#[test]
fn a_build_without_a_key_has_no_recipient_and_takes_no_yes() {
    for key in [None, Some(""), Some("phx_MADE_UP_FOR_A_TEST")] {
        let sending = made_with(key, Some(released(Channel::Stable)), false);
        assert!(sending.is_none(), "{key:?}");
    }
    let home = tempfile::tempdir().expect("a folder");
    let data = open(home.path(), None, false).expect("it opens");
    assert!(data.say_yes(&[], Timestamp::now()).is_err());
    let standing = data.standing(Timestamp::now()).expect("it reads");
    assert_eq!(standing.sends, Sends::NoRecipient);
}

/// This build has the fence and `test-support`, as every one a test drives.
#[test]
fn a_fenced_or_test_build_has_no_recipient_whatever_it_was_given() {
    const { assert!(IS_A_TESTS) };
    assert!(made_with(Some(A_KEY), Some(released(Channel::Stable)), true).is_none());
}

/// A server on this machine in the service's place.
struct StandIn {
    runtime: tokio::runtime::Runtime,
    server: wiremock::MockServer,
}

impl StandIn {
    /// One that answers every request with `status`, and sends whoever asks on to `location`.
    fn answering(status: u16, location: Option<&str>) -> StandIn {
        let runtime = tokio::runtime::Runtime::new().expect("a runtime");
        let server = runtime.block_on(async {
            let server = wiremock::MockServer::start().await;
            let mut answer = wiremock::ResponseTemplate::new(status);
            if let Some(location) = location {
                answer = answer.insert_header("location", location);
            }
            wiremock::Mock::given(wiremock::matchers::any())
                .respond_with(answer)
                .mount(&server)
                .await;
            server
        });
        StandIn { runtime, server }
    }

    fn url(&self) -> String {
        format!("{}/batch/", self.server.uri())
    }

    fn received(&self) -> Vec<wiremock::Request> {
        let asked = self.server.received_requests();
        self.runtime.block_on(asked).expect("it records")
    }
}

/// The real recipient's request, at a stand-in's address.
struct At(PostHog, String);

impl Recipient for At {
    fn terms(&self) -> Terms {
        self.0.terms()
    }

    fn request(&self, events: &[Event]) -> Request {
        Request {
            url: self.1.clone(),
            ..self.0.request(events)
        }
    }
}

#[test]
fn what_waits_reaches_the_service_as_the_bytes_the_person_is_shown() {
    let service = StandIn::answering(200, None);
    let sending = made_with(Some(A_KEY), Some(released(Channel::Dev)), false).expect("can send");
    let posthog = PostHog::with_key(A_KEY).expect("a project token");
    let home = tempfile::tempdir().expect("a folder");
    let build = Build {
        recipient: Arc::new(At(posthog, service.url())),
        ..sending.build
    };
    let data = open(home.path(), Some(build), false).expect("it opens");
    let yes: Timestamp = "2026-12-27T09:00:00Z".parse().expect("a time");
    data.say_yes(&[], yes).expect("a yes is kept");
    data.record(Fact::milestone(Milestone::FirstChatAnswered), yes)
        .expect("it is kept");
    let shown = data.standing(yes).expect("it reads").waiting;

    let mut now = yes;
    let mut came = None;
    while came.is_none() && now < yes + jiff::SignedDuration::from_hours(72) {
        came = data.send_due(&*sending.carrier, now).expect("a look");
        now += LOOK_EVERY;
    }

    assert_eq!(came, Some(Outcome::Taken));
    let received = service.received();
    assert_eq!(received.len(), 1);
    assert_eq!(received[0].url.path(), "/batch/");
    assert_eq!(received[0].headers["content-type"], "application/json");
    assert_eq!(
        Some(String::from_utf8(received[0].body.clone()).expect("text")),
        shown
    );
}

fn a_request(url: String) -> Request {
    Request {
        url,
        headers: Vec::new(),
        body: "{}".to_owned(),
    }
}

#[test]
fn a_refusal_is_an_answer_and_a_service_that_is_not_there_is_none() {
    for status in [200, 400, 401, 503] {
        let service = StandIn::answering(status, None);
        let carried = Https::default().carry(&a_request(service.url()));
        assert_eq!(carried, Carried::Answered(status));
    }
    let gone = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
    let url = format!("http://{}/batch/", gone.local_addr().expect("its address"));
    drop(gone);
    assert_eq!(Https::default().carry(&a_request(url)), Carried::NoAnswer);
}

#[test]
fn an_answer_cannot_send_usage_data_to_another_address() {
    let elsewhere = StandIn::answering(200, None);
    for status in [301, 302, 307, 308] {
        let service = StandIn::answering(status, Some(&elsewhere.url()));
        let carried = Https::default().carry(&a_request(service.url()));
        assert_eq!(carried, Carried::Answered(status));
    }
    assert!(elsewhere.received().is_empty());
}

#[test]
fn a_device_is_the_teams_own_only_where_a_maintainer_put_the_file() {
    let waiting = |marked: bool| {
        let home = tempfile::tempdir().expect("a folder");
        let build = made_with(Some(A_KEY), Some(released(Channel::Stable)), false)
            .expect("it can send")
            .build;
        if marked {
            // The folder is there from the first time purlis opened it.
            open(home.path(), None, false).expect("it opens");
            let mark = crate::machine::dir(home.path())
                .join(DIR)
                .join("internal-device");
            std::fs::write(mark, "").expect("made by hand");
        }
        let data = open(home.path(), Some(build), false).expect("it opens");
        data.say_yes(&[], Timestamp::now()).expect("a yes is kept");
        data.record(
            Fact::milestone(Milestone::FirstChatAnswered),
            Timestamp::now(),
        )
        .expect("it is kept");
        data.standing(Timestamp::now())
            .expect("it reads")
            .waiting
            .expect("it waits")
    };
    assert!(waiting(true).contains(r#""internal":true"#));
    assert!(!waiting(false).contains("internal"));
}

#[test]
fn the_mark_is_no_answer_and_a_no_leaves_it() {
    let home = tempfile::tempdir().expect("a folder");
    let build = || {
        let sending = made_with(Some(A_KEY), Some(released(Channel::Stable)), false);
        sending.map(|sending| sending.build)
    };
    let data = open(home.path(), build(), false).expect("it opens");
    let mark = crate::machine::dir(home.path())
        .join(DIR)
        .join(INTERNAL_FILE);
    std::fs::write(&mark, "").expect("made by hand");
    let marked = open(home.path(), build(), false).expect("it opens");
    let standing = marked.standing(Timestamp::now()).expect("it reads");
    assert_eq!(standing.sends, Sends::NotAnswered);
    data.say_no(Timestamp::now()).expect("a no is kept");
    assert!(mark.is_file());
}

#[test]
fn a_thing_used_is_told_from_another_and_its_id_is_not_in_what_is_told() {
    let told = used(Feature::Browser, "chat-7");
    assert_eq!(told, used(Feature::Browser, "chat-7"));
    assert_ne!(told, used(Feature::Browser, "chat-8"));
    assert!(!format!("{told:?}").contains("chat-7"));
}

#[test]
fn an_agent_purlis_does_not_ship_is_other() {
    assert_eq!(agent(None), Agent::Other);
    let shipped = Harness::ALL.map(|harness| agent(Some(harness)));
    assert_eq!(shipped, [Agent::ClaudeCode, Agent::Codex, Agent::Opencode]);
}
