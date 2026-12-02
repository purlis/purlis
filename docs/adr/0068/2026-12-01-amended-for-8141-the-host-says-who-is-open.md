# Amended for #8141, the session host says who is open in a project it holds, 2026-12-01

This adds to the 2026-10-16 amendment for #2006, which has a window that comes back take its
chats back with `programs_of`. The Repos view's sweeper (map #7990, H1.1, R-630) judges no
branch folder an open chat stands in or holds, and the window knows its own chats only once they
are put back after an open (D28.9). Where a project's chats run in the host, the host already
knows who is open, so the sweeper asks it.

1. **`open_chats_of` answers each chat program the host runs in a held project that no client
   has closed, running or ended (session protocol 1.104).** Each is answered with its number, the
   folder it started in where its start said, whether its program has ended, and its chat's own
   id (ADR 0066) only where its start named one: an id the host minted is matched to no claim,
   so the window reads such a chat as one with no id and keeps every folder. A browser is no chat
   and is not answered. It is the window's, as `programs_of` is, and a link between hosts is
   answered only the programs opened for the window it names; one that named none is refused
   `not_allowed`, never answered no chat, which would read as nobody open. A relay sends it on to
   its runner as any command. *D-8141-1, decided in implementation.*
2. **The window asks only over the link the project is held on now**, never holding or dialling
   for it, on the sweeper's thread and under no lock of the project's, and waits for the answer
   at most `sweep::Limits.host_answer_within`, 2 s, on the shared clock. A project not held on a
   link yet, and a call past the bound, read `NotAnswered`; a link gone since the hold, as at the
   host's restart, a link lost during the call and any refusal but `unknown_command` read
   `LinkLost`; `unknown_command`, `HostTooOld`. Each is who is open not known (`OpenChats.unknown`), which keeps every folder.
   *D-8141-2, decided by the ticket (D24.12).*
3. **One call at a time.** While a call is unanswered past its bound, every further read of who
   is open reads `NotAnswered` at once and asks nothing, so a hung host costs a run one bound and
   is never sent a pile of calls; once that call is answered or lost, or a whole further bound
   has passed with no word of it, the next read asks again, and a late answer is never taken for
   who is open now. *D-8141-3, decided in implementation.*
4. **Where a project's workspaces run chats on pools' runners**, the window asks its own host and
   each pool's host, and who is open is all of their chats; any that cannot say makes it not
   known. A runner that keeps the project in its own checkout runs its chats there, where none
   stands in or claims a folder of this machine's, so it answers no chat and is not asked: an idle
   pool never holds every folder as not known. *D-8141-4, decided in implementation.*
5. **Minor 1.104, no gate on the window.** A host before 1.104 refuses the call
   `unknown_command`, which is read as not known, so the window asks every host and needs no
   version constant. A window before 1.104 never asks. Nothing is written to disk, so no store is
   added (ADR 0069). *D-8141-5, the minor taken in implementation, for the protocol owner to
   confirm.*
