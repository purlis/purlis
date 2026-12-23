# Amended 2026-12-23 (§5, class 5): cargo unpacks the names a crate ships

*For #10320. Brings purlis's own wrap to what the amendment of 2026-11-05, item 3, says of a cache
home, where cargo unpacks. It records no new ruling.*

## What was wrong

That amendment says a cache home is not held by the later-code names (`PLANTED`) at the full
sandbox. Claude Code's own sandbox, on a desktop, does as it says. purlis's own wrap, which holds
Codex, opencode and every chat on a runner, held the names in every folder of the cache home. A
crate that ships a `.vscode` could not be unpacked there, so no Rust build ran on a runner.

## What changes

In the wrap, at the full sandbox, no later-code name is held in the two folders cargo unpacks into:
`registry/src` and `git/checkouts` of the project's cargo home (`caches::CARGO_UNPACKED`). A
checkout is a repository, so `.git` is among the names.

- **Everything else stays held**: the chat's own folder, its branch folders, its temp folder, the
  rest of cargo's home and every other tool's cache.
- **Each folder is freed by its own name, never where a link there points**, so one swapped for a
  link to the project frees nothing in the project.
- The floor is unchanged: it gives a chat no cache home.

## What this leaves

A folder made in one of the two and moved whole into the project brings the names it holds. The
wrap refused that before, because the names could not be made there. It is now told, not refused, by the look of
2026-11-05, as it already is for Claude Code on a desktop.
