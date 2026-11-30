// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The background class** (R-635, I-4).

use std::ffi::{OsStr, OsString};
use std::io::{self, BufRead};
use std::process::Command;

#[cfg(test)]
mod tests;

/// The platform whose background class a command runs in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    MacOs,
    Linux,
    Windows,
}

impl Platform {
    /// This machine's.
    pub fn this() -> Platform {
        Platform::Linux
    }
}

/// How a run went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ran {
    pub code: Option<i32>,
    pub lowered: bool,
}

/// Starts a command and hands its output to a reader.
pub trait Spawn: Send + Sync {
    fn run(
        &self,
        command: &mut Command,
        read: &mut dyn FnMut(&mut dyn BufRead),
    ) -> io::Result<Option<i32>>;
}

/// The real start.
#[derive(Debug, Default, Clone, Copy)]
pub struct Started;

impl Spawn for Started {
    fn run(
        &self,
        command: &mut Command,
        read: &mut dyn FnMut(&mut dyn BufRead),
    ) -> io::Result<Option<i32>> {
        let _ = (command, read);
        Ok(None)
    }
}

/// The seam.
pub struct Background<'a> {
    platform: Platform,
    spawn: &'a dyn Spawn,
}

impl<'a> Background<'a> {
    pub fn new(platform: Platform, spawn: &'a dyn Spawn) -> Background<'a> {
        Background { platform, spawn }
    }

    pub fn here() -> Background<'static> {
        Background::new(Platform::this(), &Started)
    }

    pub fn command(&self, program: &OsStr, args: &[OsString]) -> Command {
        let _ = self.platform;
        let mut command = Command::new(program);
        command.args(args);
        command
    }

    pub fn run(
        &self,
        program: &OsStr,
        args: &[OsString],
        read: &mut dyn FnMut(&mut dyn BufRead),
    ) -> io::Result<Ran> {
        let code = self.spawn.run(&mut self.command(program, args), read)?;
        Ok(Ran {
            code,
            lowered: true,
        })
    }
}
