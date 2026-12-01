# Amended for #8492, each window keeps a share of the relayed notes, 2026-12-01

This changes point 3 of the 2026-12-01 amendment for #3380, which has the desktop's host keep at
most 1024 of the window's notes of the browsers its relays send on, letting go of the one kept
longest past that.

1. **The 1024 are shared out between windows as they note, and one window's noting never lets
   go of another's notes.** Letting go of the note kept longest across every window let one
   window that noted many programs push out another window's notes, and that window's runner
   browsers were then ended after a crash instead of taken back. Past the bound, the host now
   lets go of the oldest note of the window (the relay's name for its link, `taken_back_as`)
   holding the most notes, across every runner: the noting window's own whenever it holds as
   many as any other. A window past its share takes room only from itself; a window holding
   fewer than another takes it from the one holding the most, which is past its share. The
   host-wide bound stays `MOST_NOTES_KEPT`, 1024, and no per-window constant is added: a fixed
   per-window cap would either leave the host-wide bound to the number of windows or refuse a
   window room the host has free. *D-8492-1, decided in implementation, as the issue asks.*
2. **The share is by window, not by window and runner.** A window's link to a draining runner
   and its link to the pool's runner share one name (#4248), and the notes are the one window's
   either way; splitting its share by runner would let a draining runner's leftovers cost a
   window room on the runner it now uses. *D-8492-2, decided in implementation.*
