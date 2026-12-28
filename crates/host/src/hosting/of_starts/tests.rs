// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

const PROJECT: &str = "01J9PRJCT00000000000000000";

fn window(name: &str) -> OpenedBy {
    OpenedBy::Relayed(Some(name.to_owned()))
}

fn asked(starts: &mut StartsSeen, run: &str, by: &OpenedBy) -> StartCameTo {
    starts.came_to(run, PROJECT, by, None)
}

#[test]
fn a_window_is_told_of_no_other_windows_start() {
    let mut starts = StartsSeen::default();
    let ours = window("ours");
    assert!(starts.begins("R1", PROJECT, ours.clone()));
    starts.runs("R1", &RunSandbox::By("landlock".into()));
    assert_eq!(
        asked(&mut starts, "R1", &window("theirs")),
        StartCameTo::NotKnown {}
    );
    assert_eq!(
        asked(&mut starts, "R2", &OpenedBy::Relayed(None)),
        StartCameTo::NotKnown {},
        "a link that named no window"
    );
    assert_eq!(
        asked(&mut starts, "R1", &ours),
        StartCameTo::Ran {
            sandbox: RunSandbox::By("landlock".into())
        }
    );
}

#[test]
fn a_run_sent_again_while_the_first_may_run_is_not_known() {
    let mut starts = StartsSeen::default();
    let ours = window("ours");
    assert!(starts.begins("R1", PROJECT, ours.clone()));
    starts.runs("R1", &RunSandbox::Off);
    assert!(starts.begins("R1", PROJECT, ours.clone()));
    starts.over("R1");
    assert_eq!(asked(&mut starts, "R1", &ours), StartCameTo::NotKnown {});
}

#[test]
fn a_run_refused_and_sent_again_is_what_the_second_came_to() {
    let mut starts = StartsSeen::default();
    let ours = window("ours");
    assert!(starts.begins("R1", PROJECT, ours.clone()));
    starts.over("R1");
    assert!(starts.begins("R1", PROJECT, ours.clone()));
    assert_eq!(asked(&mut starts, "R1", &ours), StartCameTo::Starting {});
    starts.runs("R1", &RunSandbox::Off);
    assert_eq!(
        asked(&mut starts, "R1", &ours),
        StartCameTo::Ran {
            sandbox: RunSandbox::Off
        }
    );
}

/// The start asked of may be one it let go of, so nothing it does not know is said to have
/// started nothing any more.
#[test]
fn past_the_most_kept_a_start_it_does_not_know_is_not_known() {
    let mut starts = StartsSeen::default();
    let ours = window("ours");
    for run in 0..=MOST_KEPT {
        assert!(starts.begins(&run.to_string(), PROJECT, ours.clone()));
        starts.runs(&run.to_string(), &RunSandbox::Off);
    }
    assert_eq!(asked(&mut starts, "0", &ours), StartCameTo::NotKnown {});
    assert_eq!(asked(&mut starts, "never", &ours), StartCameTo::NotKnown {});
    assert_ne!(asked(&mut starts, "1", &ours), StartCameTo::NotKnown {});
}

/// Each host is another one, and what a log prints of one never holds its name.
#[test]
fn a_host_is_named_anew_each_time_and_no_log_prints_its_name() {
    let (one, another) = (StartsSeen::default(), StartsSeen::default());
    assert_eq!(one.host().len(), 64);
    assert_ne!(one.host(), another.host());
    assert!(!format!("{one:?}").contains(one.host()));
}
