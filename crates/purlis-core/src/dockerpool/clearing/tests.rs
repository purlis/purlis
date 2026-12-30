// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::dockerpool::tests::{FakeDocker, ID, inspected, made};

/// The container that clears, and the one that holds its name for a start.
pub(crate) const CLEARS: &str = "c1ea000000000000000000000000000000000000000000000000000000000000";
pub(crate) const HOLDS: &str = "401d000000000000000000000000000000000000000000000000000000000000";

const DESKTOP: &str = "desktop-1";

/// **A `docker` that gives a clearing's name to one container at a time**, over a [`FakeDocker`]
/// for everything else, which logs each call. As the engine does: a second `container create` of
/// the name fails with Docker's words for it, a container made with `--rm` goes as it ends, and a
/// `start` of one that is gone fails. `at` puts a file there:
///
/// - `held`: the container that has the name, as `container ls` prints it, `<id> [<label>] <state>`;
/// - `create-fails`: what a `container create` fails with;
/// - `once-made`, `as-it-clears`, `as-it-starts`: a script run once the name is taken, while the
///   clearing runs, and as the runner starts;
/// - `says`: what the clearing prints, and `clear-exit` its exit code;
/// - `stuck`: no container that has the name can be removed.
pub(crate) struct Engine {
    pub(crate) fake: FakeDocker,
}

impl Engine {
    pub(crate) fn over(fake: FakeDocker) -> Engine {
        let folder = fake.file_path("engine-with-names");
        std::fs::create_dir(&folder).unwrap();
        let script = format!(
            r#"#!/bin/sh
d='{folder}'
log() {{ echo "$*" >> '{log}'; }}
last() {{ for a in "$@"; do :; done; echo "$a"; }}
has_name() {{ [ -f "$d/held" ] && grep -q "^$1 " "$d/held"; }}
case "$1 $2" in
  'container create')
    log "$@"
    [ -f "$d/create-fails" ] && {{ cat "$d/create-fails" >&2; exit 1; }}
    [ -f "$d/held" ] && {{ echo 'Error response from daemon: Conflict. The container name is already in use by another container.' >&2; exit 125; }}
    p=; n=; for a in "$@"; do [ "$p" = --name ] && n=$a; p=$a; done
    echo "$n" > "$d/name"
    case "$*" in
      *purlis.holds=start*) id={HOLDS}; label='[start]' ;;
      *) id={CLEARS}; label='[]' ;;
    esac
    echo "$id $label created" > "$d/held"
    echo "$id"
    [ -f "$d/once-made" ] && sh "$d/once-made"
    exit 0 ;;
  'container start')
    log "$@"
    has_name "$(last "$@")" || {{ echo 'Error response from daemon: No such container' >&2; exit 1; }}
    sed -i.was 's/created/running/' "$d/held"
    [ -f "$d/as-it-clears" ] && sh "$d/as-it-clears"
    has_name "$(last "$@")" || exit 137
    rm -f "$d/held"
    cat "$d/says" 2>/dev/null
    exit "$(cat "$d/clear-exit" 2>/dev/null || echo 0)" ;;
  'container rm')
    id=$(last "$@")
    if [ "$id" = {CLEARS} ] || [ "$id" = {HOLDS} ]; then
      log "$@"
      has_name "$id" || {{ echo 'Error response from daemon: No such container' >&2; exit 1; }}
      [ -f "$d/stuck" ] && {{ echo 'removal is stuck' >&2; exit 1; }}
      rm -f "$d/held"; exit 0
    fi ;;
  'container ls')
    case "$*" in *purlis.holds*)
      log "$@"
      [ -f "$d/held" ] && {{ read -r id rest < "$d/held"; echo "$id $(cat "$d/name") $rest"; }}
      exit 0 ;;
    esac ;;
  'start '*) [ -f "$d/as-it-starts" ] && sh "$d/as-it-starts" ;;
esac
exec '{docker}' "$@"
"#,
            folder = folder.display(),
            log = fake.file_path("log").display(),
            docker = fake.file_path("docker").display(),
        );
        stand_in::program(&folder, "docker", &script);
        let engine = Engine { fake };
        engine.at("name", &made().clear_container());
        engine.at("says", "build-outputs v1 4096 done -\n");
        engine
    }

    /// One whose runner is stopped.
    fn stopped() -> Engine {
        Engine::over(FakeDocker::new(&stopped(false)))
    }

    pub(crate) fn docker(&self) -> Docker {
        Docker::at(self.fake.file_path("engine-with-names/docker"))
            .with_settings_in(self.fake.file_path("settings"))
    }

    pub(crate) fn at(&self, name: &str, text: &str) {
        self.fake.set(&format!("engine-with-names/{name}"), text);
    }

    /// Whether a container has the name.
    pub(crate) fn is_held(&self) -> bool {
        self.fake.file_path("engine-with-names/held").exists()
    }

    fn clears(&self) -> Result<Clearing, Refused> {
        self.docker().clear_home(&made(), &made(), DESKTOP)
    }

    /// The calls that took, ran or let go of the name, or started the runner, each by its first
    /// words and whose container it was.
    pub(crate) fn calls(&self) -> Vec<String> {
        self.fake
            .file("log")
            .lines()
            .filter_map(|line| {
                let whose = |line: &str| match line {
                    _ if line.contains(CLEARS) => "clearing",
                    _ if line.contains(HOLDS) => "hold",
                    _ if line.contains("purlis.holds=start") => "hold",
                    _ if line.contains(COMMAND) => "clearing",
                    _ => "other",
                };
                ["container create", "container start", "container rm"]
                    .into_iter()
                    .find(|verb| line.starts_with(verb))
                    .map(|verb| format!("{} {}", &verb["container ".len()..], whose(line)))
                    .or_else(|| (line == format!("start {ID}")).then(|| "start runner".to_owned()))
            })
            .collect()
    }

    /// The script that has Docker say the runner runs.
    pub(crate) fn it_runs(&self) -> String {
        format!(
            "cat > '{}' <<'SAID'\n{}\nSAID\n",
            self.fake.file_path("inspect").display(),
            stopped(true)
        )
    }
}

fn stopped(runs: bool) -> serde_json::Value {
    let mut inspect = inspected();
    inspect[0]["State"]["Running"] = runs.into();
    inspect[0]["State"]["FinishedAt"] = "2026-11-01T00:00:00Z".into();
    inspect
}

const CLEARED: HomeCleared = HomeCleared {
    bytes: 4096,
    more: false,
    again: None,
};

#[test]
fn a_clearing_says_what_it_did_in_its_last_line() {
    let said = HomeCleared {
        bytes: 28_000_000_000,
        more: true,
        again: Some(1_764_003_600),
    };
    assert_eq!(said.line(), "build-outputs v1 28000000000 more 1764003600");
    assert_eq!(
        HomeCleared::said(&format!("a line before\n{}\n", said.line())),
        Some(said)
    );
    assert_eq!(
        HomeCleared::said("build-outputs v1 4096 done -\n"),
        Some(CLEARED)
    );
    for not_it in [
        "",
        "build-outputs v2 1 done -",
        "build-outputs v1 1 done",
        "build-outputs v1 1 perhaps -",
        "build-outputs v1 1 done - more",
        "build-outputs v1 1 done -\nthen something else",
    ] {
        assert_eq!(HomeCleared::said(not_it), None, "{not_it}");
    }
}

/// **The container that clears is shaped as the one that reads a home** (#4861): no network, no
/// capability, no way to more, its root read-only, the runner's user. It is given the one home, to
/// write, where the runner has it, and nothing else: no socket, no folder of this machine, no
/// variable. It goes as it ends, and its image is never pulled.
#[test]
fn a_clearings_container_is_given_the_home_and_nothing_else() {
    let args = made().clear_home_args(&made(), DESKTOP);
    let after = |flag: &str| -> Vec<&str> {
        args.windows(2)
            .filter(|two| two[0] == flag)
            .map(|two| two[1].as_str())
            .collect()
    };
    assert_eq!(args[..2], ["container", "create"]);
    for flag in ["--rm", "--pull=never", "--read-only"] {
        assert!(args.iter().any(|word| word == flag), "{flag}: {args:?}");
    }
    assert_eq!(after("--network"), ["none"]);
    assert_eq!(after("--cap-drop"), ["ALL"]);
    assert_eq!(after("--security-opt"), ["no-new-privileges"]);
    assert_eq!(after("--user"), ["10001:10001"]);
    assert_eq!(after("--name"), ["purlis-runner-first-clear"]);
    assert_eq!(
        after("--mount"),
        ["type=volume,source=purlis-runner-first-home,target=/home/purlis"]
    );
    assert_eq!(after("--entrypoint"), [PURLIS]);
    for never in ["--env", "-e", "--env-file", "--volume", "-v", "--cap-add"] {
        assert!(!args.iter().any(|word| word == never), "{never}: {args:?}");
    }
    assert_eq!(args.last().map(String::as_str), Some(COMMAND));
}

#[test]
fn a_stopped_runners_home_is_cleared_once_its_name_is_taken() {
    let engine = Engine::stopped();
    assert_eq!(engine.clears(), Ok(Clearing::Done(CLEARED)));
    assert_eq!(engine.calls(), ["create clearing", "start clearing"]);
    let log = engine.fake.file("log");
    let at = |words: &str| log.find(words).unwrap_or_else(|| panic!("{words}: {log}"));
    assert!(
        at("container create") < at("container inspect")
            && at("container inspect") < at("container start"),
        "the runner is asked after once the name is taken: {log}"
    );
}

/// **The runner started first**: it runs by when the clearing has the name, so nothing is cleared.
#[test]
fn a_home_whose_runner_started_as_its_name_was_taken_is_not_cleared() {
    let engine = Engine::stopped();
    engine.at("once-made", &engine.it_runs());
    assert_eq!(engine.clears(), Ok(Clearing::Runs));
    assert_eq!(engine.calls(), ["create clearing", "rm clearing"]);
    assert!(!engine.is_held(), "the name is let go");
}

/// **The clearing started first**: the start stops it, and only then starts the runner, with the
/// name held until it runs.
#[test]
fn a_start_stops_the_clearing_before_its_runner_runs() {
    let engine = Engine::stopped();
    engine.at("held", &format!("{CLEARS} [] running\n"));
    engine.at("as-it-starts", &engine.it_runs());
    let resumed = engine.docker().resumed(&made());
    assert_eq!(resumed.map(|resumed| resumed.started), Ok(true));
    assert_eq!(
        engine.calls(),
        [
            "create hold",
            "rm clearing",
            "create hold",
            "start runner",
            "rm hold"
        ]
    );
    assert!(!engine.is_held(), "the name is let go");
}

/// **A clearing asked for while a runner starts** finds the name held, and does nothing.
#[test]
fn a_home_whose_runner_is_starting_is_not_cleared() {
    let engine = Engine::stopped();
    let docker = engine.docker();
    let held = docker.held_for_a_start(&made(), None).unwrap();
    assert_eq!(engine.clears(), Ok(Clearing::Busy));
    assert!(!engine.calls().contains(&"start clearing".to_owned()));
    docker.runs_now(&made(), held, true);
    assert!(!engine.is_held());
}

/// **A start whose runner did not start lets its own hold go**, and leaves one another desktop
/// took for the same runner.
#[test]
fn a_failed_start_lets_go_of_its_own_hold_alone() {
    let engine = Engine::stopped();
    let docker = engine.docker();
    let ours = docker.held_for_a_start(&made(), None).unwrap();
    let theirs = docker.held_for_a_start(&made(), None).unwrap();
    docker.runs_now(&made(), theirs, false);
    assert!(engine.is_held(), "another start may still hold it");
    docker.runs_now(&made(), ours, false);
    assert!(!engine.is_held());
}

/// **A second desktop's look leaves a clearing that runs alone.**
#[test]
fn a_home_another_desktop_clears_is_left_to_it() {
    let engine = Engine::stopped();
    engine.at("held", &format!("{CLEARS} [] running\n"));
    assert_eq!(engine.clears(), Ok(Clearing::Busy));
    assert_eq!(engine.calls(), ["create clearing"]);
    assert!(engine.is_held());
}

/// **A clearing that cannot be stopped is no reason to run two writers**: the start is refused,
/// with the container's name, and the runner does not start.
#[test]
fn a_runner_does_not_start_while_its_clearing_cannot_be_stopped() {
    let engine = Engine::stopped();
    engine.at("held", &format!("{CLEARS} [] running\n"));
    engine.at("stuck", "");
    let refused = engine.docker().resumed(&made()).unwrap_err();
    assert!(refused.0.contains("purlis-runner-first-clear"), "{refused}");
    assert!(!engine.calls().contains(&"start runner".to_owned()));
}

/// **A Docker that makes no more containers still starts the runners it has**, and a clearing that
/// began meanwhile is stopped once the runner runs.
#[test]
fn a_start_that_cannot_hold_the_name_stops_a_clearing_after_it() {
    let engine = Engine::stopped();
    engine.at("create-fails", "no space left on device");
    engine.at(
        "as-it-starts",
        &format!(
            "{}\necho '{CLEARS} [] running' > '{}'\n",
            engine.it_runs(),
            engine.fake.file_path("engine-with-names/held").display()
        ),
    );
    let resumed = engine.docker().resumed(&made());
    assert_eq!(resumed.map(|resumed| resumed.started), Ok(true));
    assert_eq!(
        engine.calls(),
        ["create hold", "start runner", "rm clearing"]
    );
}

/// **What a desktop that quit left does not keep the home from ever being cleared**: a container
/// that has the name and does not run is left for ten minutes, then removed.
#[test]
fn a_container_left_with_the_name_goes_after_ten_minutes() {
    let engine = Engine::stopped();
    engine.at("held", &format!("{CLEARS} [] created\n"));
    let docker = engine.docker();
    let holder = docker.holder(&made()).unwrap().unwrap();
    let first = Instant::now();
    docker.left_behind(&holder, first);
    docker.left_behind(&holder, first + Duration::from_secs(9 * 60));
    assert!(engine.is_held(), "what made it may be about to start it");
    docker.left_behind(&holder, first + Duration::from_secs(10 * 60));
    assert!(!engine.is_held());
    assert_eq!(engine.clears(), Ok(Clearing::Done(CLEARED)));
}

/// **A start takes the name from what a desktop that quit left**, whatever it is.
#[test]
fn a_start_is_not_kept_by_what_was_left_with_the_name() {
    for left in [
        format!("{CLEARS} [] exited\n"),
        format!("{HOLDS} [start] created\n"),
    ] {
        let engine = Engine::stopped();
        engine.at("held", &left);
        engine.at("as-it-starts", &engine.it_runs());
        let resumed = engine.docker().resumed(&made());
        assert_eq!(resumed.map(|resumed| resumed.started), Ok(true), "{left}");
        assert!(!engine.is_held(), "{left}");
    }
}

/// **A clearing that failed is one of which nothing is known**: its container is ended, and what
/// it said is the reason.
#[test]
fn a_clearing_that_fails_is_ended_and_says_why() {
    let engine = Engine::stopped();
    engine.at("clear-exit", "1");
    assert!(engine.clears().is_err());
    let engine = Engine::stopped();
    engine.at("says", "something else\n");
    let why = engine.clears().unwrap_err();
    assert!(why.0.contains("did not say what it did"), "{why}");
    assert_eq!(
        engine.calls(),
        ["create clearing", "start clearing", "rm clearing"]
    );
}

/// **A clearing its runner's start stopped is no failure.**
#[test]
fn a_clearing_stopped_by_a_start_says_its_runner_runs() {
    let engine = Engine::stopped();
    engine.at(
        "as-it-clears",
        &format!(
            "{}\nrm '{}'\n",
            engine.it_runs(),
            engine.fake.file_path("engine-with-names/held").display()
        ),
    );
    assert_eq!(engine.clears(), Ok(Clearing::Runs));
}

/// **An image that is not there is said, and never pulled.**
#[test]
fn a_home_is_left_as_it_is_where_its_image_is_not_there() {
    let engine = Engine::stopped();
    engine.at("create-fails", "Error: No such image: purlis-runner");
    let why = engine.clears().unwrap_err();
    assert!(why.0.contains("No such image"), "{why}");
    let log = engine.fake.file("log");
    assert!(!log.contains("pull ") && !log.contains("start "), "{log}");
}

/// **A runner's removal ends the clearing of its home first**, which mounts the volume that goes.
#[test]
fn a_removed_runners_clearing_goes_before_its_home() {
    let engine = Engine::stopped();
    engine.at("held", &format!("{CLEARS} [] running\n"));
    engine.docker().remove(&made()).unwrap();
    assert!(!engine.is_held());
    let log = engine.fake.file("log");
    let at = |words: &str| log.find(words).unwrap_or_else(|| panic!("{words}: {log}"));
    assert!(at(CLEARS) < at("volume rm"), "{log}");
}

#[test]
fn a_clearings_container_is_not_a_runner() {
    use crate::dockerpool::serves_a_runner;
    assert!(serves_a_runner(
        &made().clear_container(),
        Some(made().runner.name())
    ));
}

#[test]
fn the_engines_disk_is_what_df_says_of_it() {
    let engine = Engine::stopped();
    engine.fake.set(
        "free",
        "Filesystem 1024-blocks Used Available Capacity Mounted on\noverlay 1000 900 100 90% /\n",
    );
    assert_eq!(
        engine.docker().disk(made().runner.image()),
        Some((100 * 1024, 1000 * 1024))
    );
    engine.fake.set("free", "nothing df prints\n");
    assert_eq!(engine.docker().disk(made().runner.image()), None);
}

/// **A start that lost the name while it had it stops the clearing that took it**: a desktop that
/// slept between the two is behind one that found its container left there.
#[test]
fn a_start_that_lost_the_name_stops_the_clearing_that_took_it() {
    let engine = Engine::stopped();
    engine.at(
        "as-it-starts",
        &format!(
            "{}\necho '{CLEARS} [] running' > '{}'\n",
            engine.it_runs(),
            engine.fake.file_path("engine-with-names/held").display()
        ),
    );
    let resumed = engine.docker().resumed(&made());
    assert_eq!(resumed.map(|resumed| resumed.started), Ok(true));
    assert_eq!(
        engine.calls(),
        ["create hold", "start runner", "rm clearing"]
    );
    assert!(!engine.is_held());
}

/// **A runner started past purlis, by a person's own `docker start`, ends the clearing**: its
/// desktop asks after the runner as it works.
#[test]
fn a_clearing_ends_where_its_runner_is_started_past_purlis() {
    let engine = Engine::stopped();
    engine.at(
        "as-it-clears",
        &format!(
            "{}\nn=0; while [ -f '{}' ] && [ $n -lt 100 ]; do n=$((n+1)); sleep 0.05; done\n",
            engine.it_runs(),
            engine.fake.file_path("engine-with-names/held").display()
        ),
    );
    assert_eq!(engine.clears(), Ok(Clearing::Runs));
    assert!(engine.calls().contains(&"rm clearing".to_owned()));
}
