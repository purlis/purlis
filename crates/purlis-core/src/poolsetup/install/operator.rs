// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The cluster operator this purlis installs**: which image that is.

use super::{OPERATOR_REPOSITORY, is_by_digest};

/// **The image the operator is installed from**: the release's, from the mirror the person named
/// where that holds the same digest; else, in a build that names none, the one they named. So a
/// digest typed for an earlier build never goes with this one's files.
#[must_use]
pub fn image_for(chosen: Option<&str>) -> Option<&str> {
    picked(
        named_by_the_release(option_env!("PURLIS_OPERATOR_IMAGE")),
        chosen,
    )
}

/// `said`, where it is purlis's own operator by its digest. Anything else counts as none.
fn named_by_the_release(said: Option<&str>) -> Option<&str> {
    said.filter(|image| is_by_digest(image) && repository(image) == OPERATOR_REPOSITORY)
}

fn picked<'a>(release: Option<&'a str>, chosen: Option<&'a str>) -> Option<&'a str> {
    match release {
        Some(release) => chosen
            .filter(|chosen| same_image(chosen, release))
            .or(Some(release)),
        None => chosen,
    }
}

fn repository(image: &str) -> &str {
    image.split_once('@').map_or(image, |(name, _)| name)
}

/// Whether two images are the same by digest, wherever each is pulled from.
pub(super) fn same_image(one: &str, other: &str) -> bool {
    is_by_digest(one)
        && is_by_digest(other)
        && one.split_once('@').map(|(_, digest)| digest)
            == other.split_once('@').map(|(_, digest)| digest)
}

#[cfg(test)]
pub(super) mod tests;
