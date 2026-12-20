// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! `release-manifest`: the release workflow's one call into the rules in [`release_manifest`].
//!
//! Arguments in, the manifest and its weekly twin out (OB-17), and every decision it could get
//! wrong is in the library beside it where a test can watch it get it right. This file reads
//! argv, reads the `.sig` files off the disk and prints what it wrote — nothing else,
//! deliberately: a release tool whose logic lives in its `main` is a release tool nothing tests.
//!
//! ```text
//! release-manifest --channel dev --version 0.2.0-dev.42 \
//!                  --pub-date 2026-09-22T10:00:00Z --notes "..." \
//!                  --dir dist --base-url https://github.com/…/releases/download/dev \
//!                  --entry darwin-aarch64=charter.app.tar.gz \
//!                  --entry linux-x86_64-appimage=charter_0.2.0_amd64.AppImage \
//!                  --tauri-config app/src-tauri/tauri.conf.json --out dist \
//!                  [--runner-image dist/runner-image.txt] \
//!                  [--dev-lane-image dist/dev-lane-image.txt]
//! ```
//!
//! `--runner-image` names the file holding the line of the runner image the release built, and
//! its `.sig` beside it, which `sign-runner-image` made (#2749): the manifest names it as
//! `runnerImage`. `--dev-lane-image` names the dev-lane image's the same way (#9610), signed by
//! `sign-runner-image --dev-lane`, and the manifest names it as `devLaneImage`. One the app
//! would not take is left out with a warning, and the release goes on.
//!
//! Each `--entry` names a file in `--dir`; its signature is read from `<file>.sig` beside it,
//! which is where the bundler puts one — and **a missing `.sig` is an error rather than an
//! empty signature**, because "the file is not there" and "the file is empty" are the same
//! unsigned release and only one of them says so.

use std::path::{Path, PathBuf};

use purlis_core::updates::Channel;
use release_manifest::{Entry, Images, RunnerImage, assemble_images, published};

fn main() -> std::process::ExitCode {
    match run(std::env::args().skip(1).collect()) {
        Ok(wrote) => {
            for path in wrote {
                println!("{}", path.display());
            }
            std::process::ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("release-manifest: {why}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn run(args: Vec<String>) -> Result<Vec<PathBuf>, String> {
    let mut channel = None;
    let mut version = String::new();
    let mut pub_date = String::new();
    let mut notes = String::new();
    let mut dir = PathBuf::new();
    let mut base_url = String::new();
    let mut out = PathBuf::new();
    let mut config = PathBuf::new();
    let mut entries: Vec<(String, String)> = Vec::new();
    let mut runner_image: Option<PathBuf> = None;
    let mut dev_lane_image: Option<PathBuf> = None;

    let mut rest = args.into_iter();
    while let Some(flag) = rest.next() {
        let mut value = || {
            rest.next()
                .ok_or_else(|| format!("{flag} wants a value after it"))
        };
        match flag.as_str() {
            "--channel" => {
                let word = value()?;
                channel = Some(
                    Channel::named(&word)
                        .ok_or_else(|| format!("{word:?} is not a channel purlis publishes"))?,
                );
            }
            "--version" => version = value()?,
            "--pub-date" => pub_date = value()?,
            "--notes" => notes = value()?,
            "--dir" => dir = PathBuf::from(value()?),
            "--base-url" => base_url = value()?,
            "--out" => out = PathBuf::from(value()?),
            "--tauri-config" => config = PathBuf::from(value()?),
            // The runner image this release built (#2749): its line, its `.sig` beside it.
            "--runner-image" => runner_image = Some(PathBuf::from(value()?)),
            // The dev-lane image built on it (#9610): its line, its `.sig` beside it.
            "--dev-lane-image" => dev_lane_image = Some(PathBuf::from(value()?)),
            "--entry" => {
                let pair = value()?;
                let (target, file) = pair
                    .split_once('=')
                    .ok_or_else(|| format!("--entry wants <target>=<file>, got {pair:?}"))?;
                entries.push((target.to_owned(), file.to_owned()));
            }
            other => return Err(format!("{other} is not a flag this tool has")),
        }
    }

    let channel = channel.ok_or("--channel is required")?;
    let rows = entries
        .into_iter()
        .map(|(target, file)| {
            let path = dir.join(&file);
            Ok(Entry {
                signature: signature_beside(&dir, &file)?,
                artifact: std::fs::read(&path)
                    .map_err(|why| format!("{} could not be read: {why}", path.display()))?,
                // The url is the base and the artifact's own name, joined here so the
                // workflow cannot name one file and link another.
                url: format!("{}/{}", base_url.trim_end_matches('/'), file),
                target,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;

    let pubkey = pubkey_in(&config)?;
    let runner_image = runner_image.as_deref().map(image_in).transpose()?;
    // A dev-lane image whose line or `.sig` cannot be read is left out, never a failed manifest:
    // it never holds the release back (#9610).
    let (dev_lane_image, unread) = dev_lane_in(dev_lane_image.as_deref());
    if let Some(why) = unread {
        eprintln!("::warning title=No dev-lane image::this release names no dev-lane image: {why}");
    }
    let images = Images {
        runner: runner_image.as_ref(),
        dev_lane: dev_lane_image.as_ref(),
    };
    let assembled = assemble_images(channel, &pubkey, &version, &pub_date, &notes, &rows, images)
        .map_err(|refused| refused.to_string())?;
    if let Some(why) = &assembled.dev_lane_left_out {
        // A workflow command, so the run's page says it; the release goes on without it.
        eprintln!("::warning title=No dev-lane image::this release names no dev-lane image: {why}");
    }
    let text = assembled.text;
    // The manifest, its weekly twin (OB-17) and a dev build's own (#8650), from one string.
    published(channel, &version, &text)
        .into_iter()
        .map(|(name, body)| {
            let path = out.join(name);
            std::fs::write(&path, body)
                .map_err(|why| format!("{} could not be written: {why}", path.display()))?;
            Ok(path)
        })
        .collect()
}

/// The image whose line is in the file at `path`, with its `.sig` beside it.
fn image_in(path: &Path) -> Result<RunnerImage, String> {
    let line = std::fs::read_to_string(path)
        .map_err(|why| format!("{} could not be read: {why}", path.display()))?;
    let (dir, file) = (
        path.parent().unwrap_or(Path::new(".")),
        path.file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default(),
    );
    Ok(RunnerImage {
        line: line.trim().to_owned(),
        signature: signature_beside(dir, file)?,
    })
}

/// The dev-lane image whose line is in the file at `path`, if one is named, or why it is left
/// out: a line or `.sig` that cannot be read leaves it out rather than failing the manifest.
fn dev_lane_in(path: Option<&Path>) -> (Option<RunnerImage>, Option<String>) {
    match path.map(image_in) {
        None => (None, None),
        Some(Ok(image)) => (Some(image), None),
        Some(Err(why)) => (None, Some(why)),
    }
}

/// `plugins.updater.pubkey` out of `tauri.conf.json` — the key the shipped app verifies with.
///
/// Read from the file the build read, not passed on the command line, so the key a release is
/// checked against cannot differ from the key the app it describes carries.
fn pubkey_in(config: &Path) -> Result<String, String> {
    let text = std::fs::read_to_string(config).map_err(|why| {
        format!(
            "--tauri-config {} could not be read: {why}",
            config.display()
        )
    })?;
    let doc: serde_json::Value = serde_json::from_str(&text)
        .map_err(|why| format!("{} is not json: {why}", config.display()))?;
    doc["plugins"]["updater"]["pubkey"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("{} carries no plugins.updater.pubkey", config.display()))
}

/// The `.sig` the bundler wrote beside an artifact.
///
/// A missing one is named as missing. Tauri's bundler writes no `.sig` at all when
/// `TAURI_SIGNING_PRIVATE_KEY` is unset — it does not write an empty one — so this is the
/// first place an unsigned release shows up, and it must not be turned into an empty string
/// that some later check might forgive.
fn signature_beside(dir: &Path, file: &str) -> Result<String, String> {
    let path = dir.join(format!("{file}.sig"));
    std::fs::read_to_string(&path).map_err(|why| {
        format!(
            "{} is not there ({why}) — the bundler writes no .sig when TAURI_SIGNING_PRIVATE_KEY \
             is unset, so this is an unsigned build",
            path.display()
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own for one test, under the system's temporary folder.
    fn folder(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("release-manifest-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// **A dev-lane image that cannot be read never fails the manifest** (#9610): a missing
    /// line, or a line with no `.sig` beside it, leaves the image out, with the reason.
    #[test]
    fn a_dev_lane_line_or_signature_that_cannot_be_read_leaves_the_image_out() {
        let dir = folder("dev-lane-unread");
        let line = dir.join("dev-lane-image.txt");
        let (image, why) = dev_lane_in(Some(&line));
        assert!(image.is_none());
        assert!(why.is_some_and(|why| why.contains("dev-lane-image.txt")));

        std::fs::write(&line, "ghcr.io/purlis/purlis-runner@sha256:0\n").unwrap();
        let (image, why) = dev_lane_in(Some(&line));
        assert!(image.is_none());
        assert!(why.is_some(), "a line with no .sig beside it");

        std::fs::write(dir.join("dev-lane-image.txt.sig"), "c2ln").unwrap();
        let (image, why) = dev_lane_in(Some(&line));
        assert_eq!(why, None);
        assert_eq!(image.unwrap().signature, "c2ln");
        assert_eq!(dev_lane_in(None), (None, None));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
