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
    };
    let refused = (0..20).find(|n| keep(&config, &long(*n)).is_err());
    let held = kept(&config).expect("what was kept is still read");
    assert_eq!(
        Some(held.len()),
        refused,
        "each one kept but the one too many"
    );
}
