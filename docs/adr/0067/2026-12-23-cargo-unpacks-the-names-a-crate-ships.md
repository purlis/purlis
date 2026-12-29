# Amended 2026-12-23 (§5, class 5): on Linux, cargo unpacks the names a crate ships

*For #10320. Narrows, on Linux, where purlis's own wrap holds the later-code names. The author's
decision, for the person to rule on in the pull request.*

## What was wrong

purlis's wrap, which on Linux holds every sandboxed chat, a runner's among them, held the
later-code names (`PLANTED`) in every folder of the project's cache home. A crate that ships a
`.vscode` could not be unpacked there, so a Rust build that needs one stopped. Claude Code's own
sandbox on macOS holds no such name in a cache home (amended 2026-11-05, item 3).

## What changes

On Linux, at the full sandbox, no later-code name is held in the two folders cargo unpacks into:
`registry/src` and `git/checkouts` of the project's cargo home (`caches::CARGO_UNPACKED`).

- **Everything else stays held**: the chat's own folder, its branch folders, its temp folder, the
  rest of cargo's home and every other tool's cache.
- **Nothing is moved across the edge of either, in or out.** A move is judged by the entry's own two
  names and a folder brings what it holds, so a project's folder could otherwise be sent there, given a
  `.vscode`, and brought back. The supervisor answers `EXDEV`, as between two disks, so a tool
  copies instead and each name it copies is judged (`Profile::may_move`).
- **Each folder is freed by its own name, never where a link there points**, so one swapped for a
  link to the project frees nothing in the project.
- **macOS is unchanged.** Seatbelt judges a move as an unlink and a create, and cannot tell it from
  removing a folder, so Codex and opencode there still hold the names in the whole cache home.
- **On Linux, a chat at the floor writes no project's cache home.** It is given none, and it would
  otherwise move out what a chat at the full sandbox wrote there.
- **The same edge holds round a folder a person lifted at the floor**: what is moved in or out of it
  is copied instead.

## What this leaves

A chat may make a link in its project to a folder in one of the two, in place of a folder of the
project's too, and a person who opens it in an editor opens what a chat could have written. That is
told, not refused: the look of 2026-11-05 now names such a link at the end of the chat's turn, within
the bounds that amendment states.
