// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::ffi::OsString;

use super::{DOTNET, JAVA, JAVA_OPTION, MARKER, arm, wanted};
use crate::sandbox::Level;

fn armed(env: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
    arm(env
        .iter()
        .map(|(key, value)| (key.into(), value.into()))
        .collect())
}

fn read(env: &[(OsString, OsString)], name: &str) -> Option<String> {
    env.iter()
        .rev()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.to_string_lossy().into_owned())
}

#[test]
fn java_and_dotnet_are_set_to_connect_over_ipv4() {
    let env = armed(&[("PATH", "/bin")]);
    assert_eq!(read(&env, JAVA).as_deref(), Some(JAVA_OPTION));
    assert_eq!(read(&env, DOTNET).as_deref(), Some("1"));
    assert_eq!(read(&env, "PATH").as_deref(), Some("/bin"));
}

#[test]
fn what_a_person_set_is_kept_and_wins() {
    // The last of a name is the one read.
    let env = armed(&[(JAVA, "-Xmx1g"), (JAVA, "-Xmx2g -Dx=y"), (DOTNET, "0")]);
    assert_eq!(
        read(&env, JAVA),
        Some(format!("{JAVA_OPTION} -Xmx2g -Dx=y"))
    );
    assert_eq!(env.iter().filter(|(key, _)| key == JAVA).count(), 1);
    assert_eq!(read(&env, DOTNET).as_deref(), Some("0"));
    let theirs = "-Djava.net.preferIPv4Stack=false";
    assert_eq!(
        read(&armed(&[(JAVA, theirs)]), JAVA).as_deref(),
        Some(theirs)
    );
}

#[test]
fn only_an_option_that_sets_the_property_counts_as_the_person_s_own() {
    for theirs in [
        "-Dnote=java.net.preferIPv4Stack",
        "-Djava.net.preferIPv4StackX=true",
        "-Dx=-Djava.net.preferIPv4Stack=false",
    ] {
        assert_eq!(
            read(&armed(&[(JAVA, theirs)]), JAVA),
            Some(format!("{JAVA_OPTION} {theirs}")),
        );
    }
    let theirs = "-Xmx1g -Djava.net.preferIPv4Stack=false";
    assert_eq!(
        read(&armed(&[(JAVA, theirs)]), JAVA).as_deref(),
        Some(theirs)
    );
}

#[test]
fn only_the_floor_on_macos_sets_them() {
    assert_eq!(wanted(Level::Floor), cfg!(target_os = "macos"));
    assert!(!wanted(Level::Full));
}

#[test]
fn a_chat_s_environment_is_composed_with_them_where_its_line_asks_and_keeps_a_profile_s_options() {
    let compose = |set: &[(String, String)]| {
        crate::chatenv::compose(
            vec![
                ("PATH".into(), "/bin".into()),
                (JAVA.into(), "-Da=b".into()),
            ],
            &crate::chatenv::Starting {
                harness: None,
                operator: &[JAVA.to_owned()],
                strip: &[],
                set,
                git_hooks: None,
                declared: &[],
            },
        )
    };
    let marker = (MARKER.to_owned(), "1".to_owned());
    let env = compose(std::slice::from_ref(&marker));
    assert_eq!(read(&env, JAVA), Some(format!("{JAVA_OPTION} -Da=b")));
    assert_eq!(read(&env, DOTNET).as_deref(), Some("1"));
    assert_eq!(read(&env, MARKER), None, "the marker is no chat's");
    let env = compose(&[(JAVA.to_owned(), "-Dprofile=1".to_owned()), marker]);
    assert_eq!(read(&env, JAVA), Some(format!("{JAVA_OPTION} -Dprofile=1")));
    let env = compose(&[]);
    assert_eq!(read(&env, JAVA).as_deref(), Some("-Da=b"));
    assert_eq!(read(&env, DOTNET), None);
}
