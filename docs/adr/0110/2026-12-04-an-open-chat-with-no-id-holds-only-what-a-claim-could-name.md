# Amended (2026-12-04, #8867, #8905): an open chat with no id holds only what a claim could name

This amends §1's list of what keeps a folder (fail closed), which names "an open chat with no
id a claim could name".

## Where purlis was

`finished::held` read any open chat with no id as holding **every** folder, claimed or not. A
chat whose start named no id (one the session host minted an id for, ADR 0068 as amended
2026-12-01) is ordinary, so in practice `purlis worktree prune` kept every folder of a
workspace: 195 of 201 in the smart-ide workspace on 2026-12-04, with 29 GB of disk left.

## The decision

An open chat with no id holds a folder only where it could hold it:

- **It started in it.** Every open chat's start folder is in `OpenChats.stand_at`, with an id
  or without one, so this is unchanged. It is the folder the chat's start named as its working
  folder, not where its shell is now: a chat whose start named none is in no `stand_at`
  (`hostedsessions.rs`, `open_chats_of`). So a chat whose shell `cd`s into another folder that
  is clean and has landed does not keep that folder, and a prune may remove it under it.
- **A claim names a chat that is not open by its id.** Such a claim reads as nobody's once its
  chat is gone, but the chat with no id may be the one that made it. It keeps the folder, and the
  reason says so and gives the way out: "a chat with no id is open, and the chat that claimed it
  may be that one: once that chat is done with the folder, run `purlis worktree done` in it from
  your terminal". A `done` with no chat is the person's, and lets any chat's claim go.

A folder that no claim names and no chat started in is not held by it. This is not the same
guard a chat with an id has. A chat with an id holds a folder by its claim, made at its first act
there, as well as by starting in it. A chat with no id at that act takes no claim at all
(`piececlaim::take`, `Writer::Free` with no chat), so a folder it works in but did not start in
is held by nothing of its own. Such a folder can go once it is clean and has landed, and
finished's own checks (nothing uncommitted, nothing unpushed, its branch merged) are what guard
it. A claim log that cannot be read, and not knowing who is open (`OpenChats.unknown`), still keep
every folder.

The reason still names no chat: the window and the host give such a chat no id, so the folder
has nothing it could be matched to. Filling in an id for such chats, so that ended task chats'
claims stop holding their folders for ever, is #8926.

This supersedes the sentence of ADR 0068 as amended 2026-12-01 (#8141, item 1) that a chat the
host minted an id for is read "as one with no id and keeps every folder": it keeps only what
this amendment says.
