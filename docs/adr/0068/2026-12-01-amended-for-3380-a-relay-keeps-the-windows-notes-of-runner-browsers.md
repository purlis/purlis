# Amended for #3380, a relay keeps the window's notes of the browsers it relays, 2026-12-01

This adds to the 2026-10-20 amendment for #2679, which has a host relay a window's link to a
runner, and to #2025, which has a window take its browsers back after a crash by the note it
keeps of each in its host.

1. **The desktop's host keeps the window's notes of what its relays send on, and never sends
   one on (session protocol 1.102).** A link between hosts keeps no note of a program (the
   grants table's `note_program` row, #4271), so a browser the window started on a pool's runner
   had none to be taken back by, and a window that crashed ended it as a browser no note names.
   A relay now answers a `local-ui` client's `note_program` itself. The notes belong to the host,
   not to one relay: each window link that asks `relay_to` gets a relay of its own, which ends
   with it, so every relay the host makes shares one store, as they share the names their links
   hold (#2744). A note is kept by the runner the relay reaches, the name the relay gives the
   window's link (`taken_back_as`, #2623, the same after the window restarts) and the program:
   a draining runner and the pool's runner share one window name (#4248), so the runner is part
   of it. It is put only into what that runner answers a link of that same window to
   `programs_of`, which answers only that window's programs (#4271). Notes come only from the
   relay the window wrote them to: whatever the runner's answer carries as a note is replaced by
   the relay's, none where it keeps none. The runner learns nothing new. *D-3380-1, decided in
   implementation, as the issue asks.*
2. **The notes live in the desktop's host's memory.** They survive the window's crash, which is
   what #3380 is for, and not a restart of the desktop's host: a browser whose note went with it
   is ended as the window comes back, as one with no note is on its own host (#2025). Nothing new
   is written to disk, so no store is added (ADR 0069). *D-3380-2, decided in implementation.*
3. **A note is let go of when its program is closed or stopped through a relay, or the runner
   answers it ended**, and the host keeps at most 1024, letting go of the one kept longest past
   that: far beyond the browsers one device runs at once. A note past `ProgramNote::MOST` is
   refused `too_large`, as a host refuses it, and the one before is kept. *D-3380-3, decided in
   implementation.*
4. **After a restart the window takes back, or ends, the browsers each pool's runner answers**
   (#4434): every browser `programs_of` answers on a pool's current runner is taken back by its
   note as one on the window's own host is, and one nothing takes back is closed on that runner,
   so none runs on with no row or tab. *D-3380-4, decided in implementation.*
5. **Minor 1.102, a gate on the window.** A window sends a note of a runner's browser only to
   a host of 1.102 or later; a relay before it would send it on to be refused, so it is sent
   none, and that browser is ended after a crash as before. A window before 1.102 sends none.
   *D-3380-5, the minor given by the protocol owner on 2026-11-30.*
