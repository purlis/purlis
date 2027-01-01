// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Removing one runner image from an engine** (#10755, D-DISK-11): by its digest, never by force,
//! each answer read from what Docker prints as data and never from its words.

use super::{Docker, EngineSaid, Failed, Image, MOST_INSPECTED, Refused, refused};

/// **What [`Docker::remove_image`] found.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageRemoval {
    /// It is removed: how many bytes it held, where Docker said.
    Removed(Option<u64>),
    /// The engine holds no such image.
    NotThere,
    /// A container uses it, so it stays.
    InUse,
}

impl Docker {
    /// **This `docker`, each runner image it downloads recorded in `config_root`**
    /// ([`crate::pulledimages`]), so the desktop can tell the images it pulled from any other.
    #[must_use]
    pub fn recording_pulls_in(&self, config_root: &std::path::Path) -> Docker {
        Docker {
            pulls_recorded_in: Some(config_root.to_path_buf()),
            ..self.clone()
        }
    }

    /// **Which engine holds this `docker`'s images**, as [`crate::pulledimages`] keeps it: a
    /// Docker by its id, as a kept runner names it, and a Podman by its socket, its store and, on
    /// another machine, that machine's host key ([`crate::sshroute::EnginePin::keyed`]). Refused
    /// for a Podman reached by Docker's client, whose id is drawn anew at every ask.
    pub fn image_engine(&self) -> Result<String, Refused> {
        if !self.is_podman_client()
            && let Ok(Some(id)) = self.engine_id()
        {
            let components = self.read(
                &["version", "--format", "{{json .Server.Components}}"].map(str::to_owned),
                MOST_INSPECTED,
            )?;
            if !super::is_podman_engine(&components) {
                return Ok(id);
            }
        }
        match self.engine_pin_said()? {
            EngineSaid::Pin(pin) => Ok(pin.keyed(self.reach.as_ref().map(|reach| &reach.key))),
            EngineSaid::PodmanOverDocker => Err(refused(
                "a Podman reached with Docker's client does not say which engine it is",
            )),
        }
    }

    /// **Removes `image` by its digest where no container uses it**, stopped ones included. Docker's
    /// own refusal is the last word: a container that came to use it meanwhile keeps it, which is
    /// no error. Refused where the engine did not say, or the removal failed otherwise.
    pub fn remove_image(&self, image: &Image) -> Result<ImageRemoval, Refused> {
        let image = image.untagged();
        let Some(size) = self.image_held(&image)? else {
            return Ok(ImageRemoval::NotThere);
        };
        if self.is_used(&image)? {
            return Ok(ImageRemoval::InUse);
        }
        let removing = ["image", "rm", image.as_str()].map(str::to_owned);
        match self.run(&removing, None, MOST_INSPECTED) {
            Ok(_) => Ok(ImageRemoval::Removed(size)),
            Err(_) if self.is_used(&image).unwrap_or(false) => Ok(ImageRemoval::InUse),
            Err(why) => Err(why),
        }
    }

    /// Whether the engine holds `image`, and the bytes it says it holds: `None` only where its list
    /// of images was read and has none of that digest.
    pub(crate) fn image_held(&self, image: &Image) -> Result<Option<Option<u64>>, Refused> {
        match self.json_or_late(
            &["image", "inspect", image.as_str()],
            "docker image inspect",
        ) {
            Ok(inspected) => Ok(Some(
                inspected
                    .pointer("/0/Size")
                    .and_then(serde_json::Value::as_u64),
            )),
            Err(Failed::Late(why)) => Err(why),
            Err(Failed::Refused(_)) => {
                let listed = self.read(
                    &["image", "ls", "--digests", "--format", "{{.Digest}}"].map(str::to_owned),
                    MOST_INSPECTED,
                )?;
                let digest = format!("sha256:{}", image.digest());
                Ok(listed
                    .lines()
                    .any(|line| line.trim() == digest)
                    .then_some(None))
            }
        }
    }

    /// Whether a container on the engine, whoever made it, is of `image`.
    fn is_used(&self, image: &Image) -> Result<bool, Refused> {
        let listed = self.read(
            &[
                "container".into(),
                "ls".into(),
                "--all".into(),
                "--quiet".into(),
                "--filter".into(),
                format!("ancestor={}", image.as_str()),
            ],
            MOST_INSPECTED,
        )?;
        Ok(!listed.trim().is_empty())
    }
}
