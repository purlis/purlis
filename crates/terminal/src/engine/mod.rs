// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A terminal's state, held headless: what a harness has drawn, whether or not a pane shows it.
//!
//! The core owns one engine per session, so a hidden session costs memory and no UI resources.
//! The UI asks for a [`Screen`] only when it shows the pane.

use std::time::Instant;

mod alacritty;
mod pane_rules;
mod snapshot;

pub use alacritty::AlacrittyEngine;

/// **A terminal's cells as they stand** ([`AlacrittyEngine::grid_within`]): the grid in use, which
/// is the alternate one while a full-screen program has it, and never the one behind it. The
/// `Debug` of it, of its rows and of their cells says their size, and never what they draw.
#[derive(Clone, PartialEq, Eq)]
pub struct Grid {
    pub size: Size,
    /// How many of [`Self::rows`] are history, above the screen.
    pub history: usize,
    /// Top to bottom.
    pub rows: Vec<Row>,
    /// The cursor's row, counted from the screen's first, and its column. None where the program
    /// hid it.
    pub cursor: Option<(u16, u16)>,
}

impl std::fmt::Debug for Grid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Grid")
            .field("size", &self.size)
            .field("history", &self.history)
            .field("rows", &self.rows)
            .field("cursor", &self.cursor)
            .finish()
    }
}

/// One row of a [`Grid`].
#[derive(Clone, PartialEq, Eq)]
pub struct Row {
    /// Each character it holds, a wide one once, at its first column.
    pub cells: Vec<Cell>,
    /// Whether the terminal wrapped it: the next row goes on with the same line.
    pub wraps: bool,
}

impl std::fmt::Debug for Row {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Row")
            .field("cells", &self.cells)
            .field("wraps", &self.wraps)
            .finish()
    }
}

/// One character of a [`Row`].
#[derive(Clone, PartialEq, Eq)]
pub struct Cell {
    pub column: u16,
    /// What it draws: a blank for a cell that holds a control character.
    pub c: char,
    /// The characters of no width drawn on it.
    pub marks: Vec<char>,
    /// The program drew it as hidden.
    pub hidden: bool,
}

impl std::fmt::Debug for Cell {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Cell")
            .field("column", &self.column)
            .field("c", &self.c)
            .field("hidden", &self.hidden)
            .finish_non_exhaustive()
    }
}

/// How many lines of history a chat's terminal keeps, wherever it runs: in the window or in the
/// session host. The pane showing it is told, so its own terminal keeps the same.
pub const SCROLLBACK: u32 = 5_000;

/// A terminal's size in character cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub columns: u16,
    pub rows: u16,
}

impl Size {
    /// The smallest terminal an engine keeps. A UI asks for 0×0 for a collapsed pane, and the
    /// grid cannot be that small.
    pub const MIN: Size = Size {
        columns: 2,
        rows: 1,
    };

    /// This size, raised to at least [`Size::MIN`] on each side.
    pub fn at_least_min(self) -> Size {
        Size {
            columns: self.columns.max(Self::MIN.columns),
            rows: self.rows.max(Self::MIN.rows),
        }
    }
}

/// What is on a terminal's screen right now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screen {
    pub size: Size,
    /// One entry per row, trailing blanks removed.
    pub lines: Vec<String>,
    /// Row and cell column of the cursor, zero-based. A column counts cells, so after a wide
    /// character it is not the character index into `lines[row]`.
    pub cursor: (u16, u16),
}

/// A terminal emulator with no renderer: bytes in, screen state out.
pub trait Engine: Send {
    /// Feeds output the program wrote to its terminal.
    fn advance(&mut self, bytes: &[u8]);

    /// When a synchronized update (`?2026`) the program has opened must be given up on, or
    /// `None` when none is open. A terminal left inside an update draws nothing until its own
    /// safety timeout — a second, in xterm.js — so a session holds back output that would end
    /// inside one, and this is the deadline it holds it to.
    fn open_update(&self) -> Option<Instant>;

    /// Changes the size, reflowing what is on screen. Sizes below [`Size::MIN`] are raised to it.
    fn resize(&mut self, size: Size);

    /// The current screen. A synchronized update (`?2026`) the program opened and never closed
    /// is applied first once its timeout has passed, so a program that dies mid-repaint cannot
    /// freeze its screen. That too can leave an answer owed, so [`Engine::take_replies`]
    /// follows a read of the screen.
    fn screen(&mut self) -> Screen;

    /// Bytes that, written to a blank terminal of the same size, draw what this terminal
    /// shows: its scrollback and screen with their colours and attributes, the cursor with its
    /// pen and shape, and the modes that change what keys and the mouse send. A view that
    /// shows a session late plays this first, then the session's output from that moment on.
    ///
    /// Everything this engine has read is in it, so a synchronized update the program left
    /// open is ended first: half a frame drawn beats a frame the view never sees. That can
    /// leave the program owed an answer, so [`Engine::take_replies`] follows a snapshot.
    fn snapshot(&mut self) -> Vec<u8>;

    /// [`Engine::snapshot`] with at most `history` lines of history above the screen: the
    /// newest, which are what a view that opens shows first (#4742). The lines left out are
    /// [`Engine::history`] less `history`, and a view that wants them asks again for more.
    fn snapshot_within(&mut self, history: usize) -> Vec<u8>;

    /// How many lines of history the terminal keeps above its screen now, at most
    /// [`SCROLLBACK`].
    fn history(&self) -> usize;

    /// Bytes the terminal owes the program, such as answers to a cursor-position query.
    /// They must be written back to the program's input, or programs that ask will hang.
    fn take_replies(&mut self) -> Vec<u8>;
}
