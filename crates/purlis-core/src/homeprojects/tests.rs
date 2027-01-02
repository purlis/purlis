// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::projectgate::{self, Gate};

fn a_project(at: &Path) -> Kept {
    std::fs::create_dir_all(at).unwrap();
    std::fs::write(at.join(crate::plane::MANIFEST), "").unwrap();
    let path = projectgate::project_at(at).unwrap();
    Kept {
        project: crate::scaffold::planefile::id_to_hold_by(&path).unwrap(),
        path,
        mark: None,
    }
}

fn approve(config: &Path, one: &Kept) {
    let Gate::Asks(asking) = projectgate::pass(Some(config), &one.path) else {
        panic!("it was approved already");
    };
    projectgate::approve(Some(config), &one.path, &asking.contributes).unwrap();
}

/// The project does more than it did: a persona of it is granted a tool.
fn grants_a_tool(root: &Path) {
    let persona = root.join("personas/ops");
    std::fs::create_dir_all(&persona).unwrap();
    std::fs::write(
        persona.join("persona.md"),
        "---\nrole: Ops\ntools: gh\n---\n\n# ops\n",
    )
    .unwrap();
}

fn list(config: &Path) -> PathBuf {
    crate::machine::charterd(config).join(FILE)
}

#[test]
fn the_projects_a_home_holds_are_read_back_in_the_order_they_were_kept() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    let (b, a) = (
        a_project(&dir.path().join("b")),
        a_project(&dir.path().join("a")),
    );
    assert_eq!(kept(&config).unwrap(), []);

    keep(&config, &b).unwrap();
    keep(&config, &a).unwrap();
    keep(&config, &b).unwrap();
    assert_eq!(kept(&config).unwrap(), [b.clone(), a.clone()]);

    assert!(forget(&config, &b.path).unwrap());
    assert!(!forget(&config, &b.path).unwrap());
    assert_eq!(kept(&config).unwrap(), [a]);
}

#[test]
fn a_kept_project_opens_only_while_its_approval_holds() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    let one = a_project(&dir.path().join("project"));

    // On the list, and approved by nobody.
    keep(&config, &one).unwrap();
    let why = opens(&config, &one).unwrap_err();
    assert!(why.contains("not been approved"), "{why}");

    approve(&config, &one);
    assert_eq!(opens(&config, &one).unwrap().root(), one.path);

    // It does more than was approved.
    grants_a_tool(&one.path);
    let why = opens(&config, &one).unwrap_err();
    assert!(why.contains("more than you approved"), "{why}");
}

#[test]
fn a_kept_project_whose_folder_is_a_link_or_another_project_now_stays_closed() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    let one = a_project(&dir.path().join("project"));
    approve(&config, &one);

    let another = Kept {
        project: "01J0000000000000000000000A".into(),
        ..one.clone()
    };
    let why = opens(&config, &another).unwrap_err();
    assert!(why.contains("another project"), "{why}");

    let moved = dir.path().join("moved");
    std::fs::rename(&one.path, &moved).unwrap();
    std::os::unix::fs::symlink(&moved, &one.path).unwrap();
    let why = opens(&config, &one).unwrap_err();
    assert!(why.contains("symlink"), "{why}");
}

#[test]
fn a_list_that_cannot_be_read_names_nothing_and_is_never_written_over() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    let one = a_project(&dir.path().join("project"));
    keep(&config, &one).unwrap();

    for said in ["not json", r#"{"version":2,"projects":[]}"#] {
        std::fs::write(list(&config), said).unwrap();
        kept(&config).unwrap_err();
        keep(&config, &one).unwrap_err();
        forget(&config, &one.path).unwrap_err();
        assert_eq!(std::fs::read_to_string(list(&config)).unwrap(), said);
    }
}

fn homes(config: &Path, paired: Result<bool, String>) -> Homes {
    Homes::with(config.to_path_buf(), move || paired.clone())
}

#[test]
fn a_device_opens_a_project_at_home_with_its_yes_to_what_it_was_shown() {
    use purlis_host::Homes as _;
    use purlis_session_protocol::session::HomeStands;
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    let one = a_project(&dir.path().join("project"));
    let homes = homes(&config, Ok(false));

    let asks = |stands| match stands {
        HomeStands::Asks { digest, first, .. } => (digest, first),
        other => panic!("{other:?}"),
    };
    let (shown, first) = asks(homes.open(&one.path, None).unwrap().stands);
    assert!(first);
    assert_eq!(kept(&config).unwrap(), [], "asked about, so not kept");

    // It changes between what was shown and the yes to it.
    grants_a_tool(&one.path);
    let why = homes.open(&one.path, Some(&shown)).unwrap_err();
    assert!(why.contains("changed while you were reading it"), "{why}");

    let again = homes.open(&one.path, None).unwrap();
    let HomeStands::Asks { contributes, .. } = &again.stands else {
        panic!("{again:?}");
    };
    assert_eq!(contributes["grants"]["ops"], r#"{"gh":""}"#);
    let (now, _) = asks(again.stands);
    assert_ne!(now, shown);
    let opened = homes.open(&one.path, Some(&now)).unwrap();
    assert_eq!(opened.stands, HomeStands::Open);
    assert_eq!(opened.project, one.project);
    assert_eq!(kept(&config).unwrap(), std::slice::from_ref(&one));
    assert_eq!(homes.kept().unwrap(), [opened]);

    assert_eq!(homes.leave(&one.path).was, Ok(true));
    assert_eq!(kept(&config).unwrap(), []);
}

#[test]
fn a_chat_the_last_host_left_is_kept_with_the_process_it_noted() {
    use purlis_host::Homes as _;
    let dir = tempfile::tempdir().unwrap();
    let one = a_project(&dir.path().join("project"));
    let file = crate::homechats::path(&one.path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let id = "01K6W0RKER000000000000000A";
    let kept = serde_json::json!({"v": 1, "chats": [{
        "id": id, "number": 7, "began": true, "run": "first",
    }]});
    std::fs::write(&file, kept.to_string()).unwrap();
    let mut left: purlis_host::Started = serde_json::from_value(serde_json::json!({
        "program": id, "project": one.project, "project_path": one.path, "number": 7,
        "run": "first", "process": 30, "boot": "this",
    }))
    .unwrap();
    let homes = homes(&dir.path().join("config"), Ok(false));
    let its = || {
        crate::homechats::every(&one.path).unwrap()[0]
            .process
            .clone()
    };

    homes.was_left(&left).unwrap();
    assert_eq!(
        its(),
        None,
        "a process with no start is not told from another"
    );

    left.process_started = Some("1000".into());
    homes.was_left(&left).unwrap();
    let noted = crate::homechats::Process {
        pid: 30,
        started: Some("1000".into()),
        boot: Some("this".into()),
    };
    assert_eq!(its(), Some(noted));
}

/// The project's folder, its records with it, is on a machine that did not start those chats.
#[test]
fn a_chat_comes_back_only_on_the_machine_whose_home_started_it() {
    use purlis_host::Homes as _;
    use purlis_session_protocol::session::{ProgramKind, RunSandbox};
    let dir = tempfile::tempdir().unwrap();
    let one = a_project(&dir.path().join("project"));
    let (here, there) = (dir.path().join("here"), dir.path().join("there"));
    for config in [&here, &there] {
        approve(config, &one);
        keep(config, &one).unwrap();
    }
    let starts = |config: &Path, number: u32| {
        let chat = purlis_host::ChatAtHome {
            id: format!("01K6W0RKER00000000000000{number:02}"),
            number,
            run: Some("first".into()),
            kind: ProgramKind::Harness,
            harness: None,
            profile: Some("work".into()),
            workspace: None,
            persona: None,
            cwd: Some(one.path.clone()),
            conversation: None,
            sandbox: RunSandbox::By("landlock".into()),
            without_sandbox: false,
        };
        let homes = homes(config, Ok(false));
        homes.starts(&one.path, &chat).unwrap();
        homes
            .began(&one.path, &chat.id, Some("first"), None)
            .unwrap();
        homes
            .start_went(&one.path, &chat.id, Some("first"), true)
            .unwrap();
    };
    let back = |config: &Path| -> Vec<(u32, bool)> {
        homes(config, Ok(false))
            .come_back(&one.path, &std::collections::HashSet::new())
            .unwrap()
            .iter()
            .map(|chat| (chat.number, chat.sandboxed))
            .collect()
    };
    starts(&here, 1);
    starts(&here, 2);
    assert_eq!(back(&here), [(1, true), (2, true)]);
    assert_eq!(back(&there), []);
    starts(&there, 3);
    assert_eq!(back(&there), [(3, true)]);
    assert_eq!(back(&here), [(1, true), (2, true)]);

    // Kept again, it is marked as it was; taken off the list and put back, anew.
    keep(&here, &one).unwrap();
    assert_eq!(back(&here), [(1, true), (2, true)]);
    assert!(forget(&here, &one.path).unwrap());
    keep(&here, &one).unwrap();
    assert_eq!(back(&here), []);
}

/// Whether or not it is on the list now: a stop there is one all the same. Nothing is made of it where
/// nothing was kept.
#[test]
fn a_stop_is_kept_in_any_project_a_chat_was_kept_as_running_in() {
    use purlis_host::Homes as _;
    let dir = tempfile::tempdir().unwrap();
    let (one, other) = (
        a_project(&dir.path().join("project")),
        a_project(&dir.path().join("other")),
    );
    let homes = homes(&dir.path().join("config"), Ok(false));
    let id = "01K6W0RKER000000000000000A";
    homes.start_went(&one.path, id, None, true).unwrap();
    for project in [&one, &other] {
        homes.stopped(&project.path, id).unwrap();
        homes
            .none_runs(&project.path, &std::collections::HashSet::new())
            .unwrap();
    }
    assert!(crate::homechats::running(&one.path).unwrap().is_empty());
    assert!(!crate::homechats::path(&other.path).exists());
}

/// Whether the project is a copy, whose chats are another's, is told by that store.
#[test]
fn no_chat_comes_back_where_this_machines_store_cannot_be_read() {
    use purlis_host::Homes as _;
    let dir = tempfile::tempdir().unwrap();
    let one = a_project(&dir.path().join("project"));
    let config = dir.path().join("config");
    let homes = homes(&config, Ok(false));
    let none = std::collections::HashSet::new();
    assert!(homes.come_back(&one.path, &none).unwrap().is_empty());

    let store = crate::machine::file(&config);
    std::fs::remove_file(&store).unwrap();
    std::fs::create_dir(&store).unwrap();
    let why = homes.come_back(&one.path, &none).err().unwrap();
    assert!(why.contains("is a copy could not be told"), "{why}");
}

#[test]
fn a_paired_runner_is_the_home_of_no_project() {
    use purlis_host::Homes as _;
    use purlis_session_protocol::session::HomeStands;
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    let one = a_project(&dir.path().join("project"));
    approve(&config, &one);
    keep(&config, &one).unwrap();

    // One that cannot tell whether it is one is taken for one.
    for paired in [Ok(true), Err("its peers could not be read".to_owned())] {
        let homes = homes(&config, paired);
        homes.open(&one.path, None).unwrap_err();
        let kept = homes.kept().unwrap();
        assert!(
            matches!(
                &kept[..],
                [AtHome {
                    stands: HomeStands::Closed { .. },
                    ..
                }]
            ),
            "{kept:?}"
        );
    }
}

#[test]
fn a_kept_project_opens_only_at_the_folder_it_was_approved_at() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let config = base.join("config");
    // Two checkouts of one project, which keeps its id in its manifest.
    let checkout = |at: PathBuf| {
        std::fs::create_dir_all(&at).unwrap();
        std::fs::write(
            at.join(crate::plane::MANIFEST),
            "[project]\nid = \"01J0000000000000000000000A\"\n",
        )
        .unwrap();
        at
    };
    let approved = checkout(base.join("work/project"));
    checkout(base.join("elsewhere/project"));
    let one = Kept {
        project: held_by(&approved).unwrap(),
        path: approved,
        mark: None,
    };
    assert_eq!(one.project, "01J0000000000000000000000A");
    approve(&config, &one);
    opens(&config, &one).unwrap();

    std::fs::rename(base.join("work"), base.join("moved")).unwrap();
    std::os::unix::fs::symlink(base.join("elsewhere"), base.join("work")).unwrap();
    let why = opens(&config, &one).unwrap_err();
    assert!(why.contains("the folder it was approved at"), "{why}");
}

#[test]
fn a_project_is_left_by_a_folder_in_it_or_by_the_path_it_was_kept_by() {
    use purlis_host::Homes as _;
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    let one = a_project(&dir.path().join("project"));
    let homes = homes(&config, Ok(false));
    let sub = one.path.join("sub");
    std::fs::create_dir_all(&sub).unwrap();

    keep(&config, &one).unwrap();
    let left = homes.leave(&sub);
    assert_eq!((left.root, left.was), (one.path.clone(), Ok(true)));
    assert_eq!(kept(&config).unwrap(), []);
    assert_eq!(homes.leave(&sub).was, Ok(false));

    // Its folder moved, and a link is in its place.
    keep(&config, &one).unwrap();
    let moved = one.path.with_file_name("moved");
    std::fs::rename(&one.path, &moved).unwrap();
    std::os::unix::fs::symlink(&moved, &one.path).unwrap();
    let left = homes.leave(&one.path);
    assert_eq!((left.root, left.was), (one.path.clone(), Ok(true)));

    // A list that cannot be read still says which project was meant.
    std::fs::write(list(&config), "not json").unwrap();
    let left = homes.leave(&moved.join("sub"));
    assert_eq!(left.root, moved);
    left.was.unwrap_err();
}

#[test]
fn one_host_at_a_time_is_the_home_on_a_machine() {
    use purlis_host::Homes as _;
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    let one = a_project(&dir.path().join("project"));
    approve(&config, &one);
    let (old, new) = (homes(&config, Ok(false)), homes(&config, Ok(false)));

    assert_eq!(old.is_the_home(), Ok(true));
    assert_eq!(old.open(&one.path, None).unwrap().stands, HomeStands::Open);
    assert_eq!(new.is_the_home(), Ok(false));
    let why = new.open(&one.path, None).unwrap_err();
    assert!(why.contains("another version"), "{why}");
    assert!(
        matches!(&new.kept().unwrap()[..], [AtHome { stands: HomeStands::Closed { why }, .. }]
            if why.contains("another version")),
    );
    new.leave(&one.path).was.unwrap_err();
    assert_eq!(kept(&config).unwrap(), std::slice::from_ref(&one));

    drop(old);
    assert_eq!(new.is_the_home(), Ok(true));
    assert_eq!(new.kept().unwrap()[0].stands, HomeStands::Open);
}

#[test]
fn a_list_is_never_written_longer_than_it_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    let long = |n: usize| Kept {
        project: "01J0000000000000000000000A".into(),
        path: PathBuf::from(format!("/{n}/{}", "a".repeat(8000))),
        mark: None,
    };
    let refused = (0..20).find(|n| keep(&config, &long(*n)).is_err());
    let held = kept(&config).expect("what was kept is still read");
    assert_eq!(
        Some(held.len()),
        refused,
        "each one kept but the one too many"
    );
}

/// A checkout at `at` of the project whose id is `id`.
fn a_checkout(at: PathBuf, id: &str) -> PathBuf {
    std::fs::create_dir_all(&at).unwrap();
    std::fs::write(
        at.join(crate::plane::MANIFEST),
        format!("[project]\nid = \"{id}\"\n"),
    )
    .unwrap();
    at
}

const AN_ID: &str = "01J0000000000000000000000A";
const ANOTHER_ID: &str = "01J0000000000000000000000B";

#[test]
fn a_home_waits_while_a_chat_of_another_versions_host_runs_in_a_project_of_the_list() {
    use purlis_host::Homes as _;
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    let (one, other) = (
        a_project(&dir.path().join("project")),
        a_project(&dir.path().join("other")),
    );
    approve(&config, &one);
    keep(&config, &one).unwrap();
    // The other version's host failed: it holds no lock, and its chat runs on.
    let host = crate::runnerinstall::host_folder_of(&crate::machine::charterd(&config), "1.0.0");
    std::fs::create_dir_all(&host).unwrap();
    let record = host.join(purlis_host::HOST_RECORD);
    let this = std::process::id();
    let runs_in = |project: &Kept| {
        let started = serde_json::json!({"started": {
            "program": "a-chat",
            "project": project.project,
            "project_path": project.path,
            "number": 1,
            "process": this,
            "process_started": purlis_same_user::Parents::started(this).unwrap(),
            "boot": purlis_host::this_boot(),
        }});
        std::fs::write(&record, format!("{started}\n")).unwrap();
    };
    let homes = homes(&config, Ok(false));

    runs_in(&one);
    assert_eq!(homes.is_the_home(), Ok(false));
    let kept = homes.kept().unwrap();
    assert!(
        matches!(&kept[0].stands, HomeStands::Closed { why } if why.contains("chat 1 of project.")),
        "{kept:?}"
    );
    std::fs::write(&record, "").unwrap();
    std::fs::remove_file(&record).unwrap();
    std::fs::create_dir(&record).unwrap();
    homes.is_the_home().expect_err("a record it cannot read");
    std::fs::remove_dir(&record).unwrap();

    // One in a project it is not the home of keeps it from that one alone.
    runs_in(&other);
    assert_eq!(homes.is_the_home(), Ok(true));
    assert_eq!(homes.kept().unwrap()[0].stands, HomeStands::Open);
    let why = homes.open(&other.path, None).unwrap_err();
    assert!(why.contains("another version"), "{why}");
}

#[test]
fn a_yes_is_to_the_project_and_the_folder_it_was_shown_for() {
    use purlis_host::Homes as _;
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let config = base.join("config");
    let shown = a_checkout(base.join("shown"), AN_ID);
    let copy = a_checkout(base.join("copy"), AN_ID);
    let homes = homes(&config, Ok(false));
    let HomeStands::Asks { digest, .. } = homes.open(&shown, None).unwrap().stands else {
        panic!("nobody approved it");
    };

    homes.open(&copy, Some(&digest)).unwrap_err();
    a_checkout(shown.clone(), ANOTHER_ID);
    homes.open(&shown, Some(&digest)).unwrap_err();
    assert_eq!(kept(&config).unwrap(), []);

    a_checkout(shown.clone(), AN_ID);
    assert_eq!(
        homes.open(&shown, Some(&digest)).unwrap().stands,
        HomeStands::Open
    );
}

#[test]
fn a_project_is_looked_at_again_as_its_hooks_are_about_to_be_heard() {
    use purlis_host::Homes as _;
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let config = base.join("config");
    let root = a_checkout(base.join("work/project"), AN_ID);
    let one = Kept {
        project: held_by(&root).unwrap(),
        path: root.clone(),
        mark: None,
    };
    approve(&config, &one);
    let homes = homes(&config, Ok(false));
    let judged = homes.open(&root, None).unwrap();
    homes.still_there(&judged).unwrap();

    a_checkout(root.clone(), ANOTHER_ID);
    homes.still_there(&judged).unwrap_err();
    a_checkout(root, AN_ID);
    std::fs::rename(base.join("work"), base.join("moved")).unwrap();
    std::os::unix::fs::symlink(base.join("moved"), base.join("work")).unwrap();
    homes.still_there(&judged).unwrap_err();
}
