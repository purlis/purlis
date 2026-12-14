# Amended 2026-12-14: a send's window grows, and its stall floor with it

Amends the 2026-12-01 amendment's floor (item 1) and its count (item 2), after #9627 (ADR 0068,
amended the same day).

1. **The floor.** A link slower than about 4 KiB/s from the start is still cut, since its window
   stays at 256 KiB. A send whose window Yamux grew on a fast link, to at most 8.25 MiB, waits on
   half of it between grants, and Yamux never shrinks it. If that send's link falls below about
   140 KiB/s for 30 seconds, the send is cut as stalled.
2. **The count.** "How much has gone" is still counted where the window writes the bundle. It now
   runs ahead of what the runner has read by up to the stream's grown window on each hop, where
   it once ran ahead by up to 256 KiB. The send's last byte going is still not the runner taking
   it: the answer says that.
