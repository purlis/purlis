# Amended for #9561, the session host says who holds the build slots, 2026-12-15

The build slots (`docs/design/build-slots.md`) are a pool in the session host's memory, shared by
every project it holds. Part 3 of that design has the window list who holds a slot and who waits,
and has a quiet task whose build waits for a slot say so. Both need the host to say what its pool
holds, so the protocol takes one read.

1. **`build_slots` answers the host's pool (session protocol 1.112).** The answer has the number
   of slots, their width, and every build the pool holds, builds narrow past its wait, or keeps
   waiting: holders first, then narrow builds, then waiters in their places. Each build has its
   chat's number, a label from a closed set (`cargo test`, `a build`), where it stands, its place
   where it waits, and how many whole seconds it has held or waited. *D-9561-1, decided in
   implementation.*
2. **A build's project is named only where the asking link holds it.** A window never learns the
   name of a project it does not hold, and is never sent a chat's title or words: the window
   names a build by what it holds of the chat. It is the window's, as `programs_of` is
   (`Power::ProgramsOf`), and a link between hosts is refused `not_allowed`: the slots are this
   machine's own. *D-9561-2, decided in implementation.*
3. **Minor 1.112, no gate on the window.** A host before 1.112 refuses the call
   `unknown_command`, which the window reads as no slots to show. A window before 1.112 never
   asks. Nothing is written to disk, so no store is added (ADR 0069). *D-9561-3, the minor taken
   in implementation, for the protocol owner to confirm.*
