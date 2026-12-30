# Amended for #10752, a runner makes room and says what holds its disk, 2026-12-30

Protocol 1.137 lets a runner's host say that it makes room on its disk, and what holds the disk
where it could not. **Decided in implementation**, for D-DISK-8 and D-DISK-13 of
[`docs/disk.md`](../../disk.md).

1. **`making_room` is pushed to the link that asked**, `going` true as the host starts to make room
   for its `take_code`, `take_work` or `start_program`, and false as that ask stops waiting. Two asks
   on one link share the one word. It is heard where code may be moved, and a link before 1.137 is
   told nothing.
2. **`no_room` names the holders**: `data.holders` is at most three kinds, the largest first, each
   with its bytes. A kind is one of a closed list, `branch_folders`, `caches`, `repositories` or
   `profiles`, and one a later minor adds reads as unknown. **No path, folder, branch or project is
   said.** A kind the host could not measure in time is left out, never said to be 0.
3. **A start is refused `no_room` too**, before the host makes anything of it, so a window counts the
   code among those that say nothing started. Only a chat's start is: a shell still opens on a full
   runner. **A link before 1.137 is told `not_started` in the same words**, without the numbers: its
   window takes a start's `no_room` for one that may have run.

A window before 1.137 reads a send's refusal and its words as before and passes over the holders. A host
before 1.137 clears nothing for a send, refuses only a bundle larger than what is free, and names no
holder.
