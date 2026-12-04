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

- **It stands in it.** Every open chat's folder is in `OpenChats.stand_at`, with an id or
  without one, so this is unchanged.
- **A claim names a chat that is not open by its id.** Such a claim reads as nobody's once its
  chat is gone, but the chat with no id may be the one that made it. It keeps the folder, and the
  reason says so: "a chat with no id is open, and the chat that claimed it may be that one".

A folder that no claim names and no chat stands in is not held by it. A chat holds a folder by
its claim (made at its first act there) or by standing in it, and nothing else. A chat with an
id holds nothing more than that, so neither does one without an id. A claim log that cannot be
read, and not knowing who is open (`OpenChats.unknown`), still keep every folder.

The reason still names no chat: the window and the host give such a chat no id, so the folder
has nothing it could be matched to.
