// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A removal's line says who asked, and what is known of its work** (#8165, R-163): the person
//! only for their own act in the window, a chat by its number and title, a terminal only where
//! one asked, and otherwise why the commits were safe, with the request's forge and the branch
//! it merged into. Its last commit has its subject and its time.

use purlis_core::dispatchplace::OpenChats;
use purlis_core::finished::{Forges, Request};
use purlis_core::pieces::Who;
use purlis_core::prune::mark_removal_among;
use purlis_core::sweep::{Marked, Memory, Mode, RemovedLine, RemovedWhy, Scope, Step};

use super::super::super::support::{self, Fixture, git};
use super::super::{ahead, swept_asking};
use super::{chat, cut, folder, live, project_state, you};

/// `piece`'s one Removed line, after a run in `mode` that asks `forge`.
fn line_of(f: &Fixture, piece: &str, mode: Mode, forge: Forges<'_>) -> RemovedLine {
    let records = Memory::new().unwrap();
    let scope = Scope::Folders(vec![folder(f, piece)]);
    let (_, said) = swept_asking(&f.plane, scope, mode, &records, &OpenChats::nobody, forge);
    let [line] = &records.lines()[..] else {
        panic!("one line: {said:?}");
    };
    line.clone()
}

/// The `marked` line of `worktree remove` of `piece`, asked by `who` with `open` in the app.
fn marked_by(
    f: &Fixture,
    piece: &str,
    who: &Who,
    open: &[purlis_core::piececlaim::Live],
) -> Marked {
    let now = jiff::Timestamp::from_second(1_764_000_000).unwrap();
    let marking = mark_removal_among(
        &f.plane,
        &folder(f, piece),
        false,
        false,
        (who, Some(open)),
        now,
    )
    .expect("marked")
    .expect("recorded");
    let (_, records) = project_state(f);
    let id = super::marks_in(&records, piece)[0];
    let steps = purlis_core::sweep::Records::steps_of(&records, id)
        .unwrap()
        .unwrap();
    marking.ended(&f.plane, false, now).expect("released");
    match &steps[0] {
        Step::Marked(marked) => (**marked).clone(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn only_the_person_s_own_act_says_you_removed_it() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    for piece in ["yours", "the-sweeps", "terminal", "titled", "untitled"] {
        cut(&f, piece);
    }
    assert_eq!(
        line_of(&f, "yours", you(), Forges::none()).why,
        RemovedWhy::YouRemoved
    );
    assert_eq!(
        line_of(&f, "the-sweeps", Mode::Auto, Forges::none()).why,
        RemovedWhy::OnBase,
        "nobody asked: why its commits were safe"
    );

    let from_a_terminal = marked_by(&f, "terminal", &Who::here(None, None, None), &[]);
    assert_eq!(
        (from_a_terminal.why, from_a_terminal.title),
        (RemovedWhy::FromTerminal, None)
    );
    let mut asking = live("01CHAT", 3);
    asking.title = Some("Fix the login".to_owned());
    let another = purlis_core::piececlaim::Live {
        title: Some("Another chat".to_owned()),
        ..live("01OTHER", 4)
    };
    let open = [another, asking];
    let titled = marked_by(&f, "titled", &chat("01CHAT", 3), &open);
    assert_eq!(
        (titled.why, titled.title.as_deref()),
        (RemovedWhy::ByChat { chat: 3 }, Some("Fix the login"))
    );
    let untitled = marked_by(&f, "untitled", &chat("01GONE", 5), &open);
    assert_eq!(
        (untitled.why, untitled.title),
        (RemovedWhy::ByChat { chat: 5 }, None)
    );
}

#[test]
fn a_line_names_the_request_s_forge_the_branch_it_merged_into_and_the_commit() {
    purlis_core::unsteered!();
    let f = support::plane_with_clone("api");
    let tip = |at: &std::path::Path| {
        String::from_utf8_lossy(&git(at, &["rev-parse", "HEAD"]).stdout)
            .trim()
            .to_owned()
    };
    let (here, there) = (
        ahead(&f.plane, "alpha", "api", "here"),
        ahead(&f.plane, "alpha", "api", "there"),
    );
    let (subject, heads) = (
        String::from_utf8_lossy(&git(&here, &["log", "-1", "--format=%s"]).stdout)
            .trim()
            .to_owned(),
        [tip(&here), tip(&there)],
    );
    let origin = "https://gitlab.com/acme/api.git";
    git(&f.clone, &["remote", "add", "origin", origin]);
    let [ours, theirs] = heads.clone();
    let ask = move |_: &str, _: &str, branch: &str| {
        let (number, head, base) = match branch {
            "here" => (7, ours.clone(), "main"),
            _ => (8, theirs.clone(), "release"),
        };
        Request::Merged {
            number,
            head,
            head_ref: format!("refs/merge-requests/{number}/head"),
            base: Some(base.to_owned()),
        }
    };

    let merged = line_of(&f, "here", Mode::Auto, Forges::asking(&ask));
    assert_eq!(
        merged.why,
        RemovedWhy::PrMerged {
            number: 7,
            forge: "gitlab".to_owned()
        }
    );
    assert_eq!(merged.last_commit.sha, heads[0]);
    assert_eq!(merged.last_commit.subject, subject);
    assert!(
        merged.last_commit.at.parse::<jiff::Timestamp>().is_ok(),
        "{:?}",
        merged.last_commit
    );
    assert_eq!(
        line_of(&f, "there", Mode::Auto, Forges::asking(&ask)).why,
        RemovedWhy::MergedElsewhere {
            number: 8,
            into: "release".to_owned(),
            forge: "gitlab".to_owned()
        }
    );
}
