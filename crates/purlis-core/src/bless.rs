// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **For tests only**: whether a test is asked to write its recorded expectation again (a
//! snapshot, a census, a generated file) instead of comparing against it.
//!
//! Every such test reads its own variable (`FORGE_CENSUS_BLESS`, `REPOSMODEL_SNAPSHOT_BLESS`,
//! `ARTIFACT_KIT_BLESS`, `SCALE_PROJECT_BLESS`, `CHARTER_RECORDED_BLESS`) through [`var`], which
//! panics when `CI` is set as well: a CI run that re-blessed would pass whatever the build now
//! answers, and nobody would read the diff (#8854's review).

use std::ffi::OsString;

/// The value of the bless variable `name`, if it is set. Panics when `CI` is set too.
pub fn var(name: &str) -> Option<OsString> {
    read(name, |key| std::env::var_os(key))
}

fn read(name: &str, env: impl Fn(&str) -> Option<OsString>) -> Option<OsString> {
    let value = env(name)?;
    assert!(
        env("CI").is_none(),
        "{name} is set in CI, where nothing may write a recorded expectation again: \
         bless on your own machine, read the diff, and commit it"
    );
    Some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(set: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<OsString> {
        move |key| {
            set.iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| OsString::from(v))
        }
    }

    #[test]
    fn a_bless_variable_set_outside_ci_is_read() {
        assert_eq!(
            read("X_BLESS", env(&[("X_BLESS", "1")])),
            Some(OsString::from("1"))
        );
    }

    #[test]
    fn an_unset_bless_variable_is_none_even_in_ci() {
        assert_eq!(read("X_BLESS", env(&[("CI", "true")])), None);
    }

    #[test]
    #[should_panic(expected = "X_BLESS is set in CI")]
    fn a_bless_variable_set_in_ci_panics() {
        read("X_BLESS", env(&[("X_BLESS", "1"), ("CI", "true")]));
    }
}
