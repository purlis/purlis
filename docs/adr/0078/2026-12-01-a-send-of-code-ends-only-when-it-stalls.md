# Amended 2026-12-01: a send of code ends only when it stalls, and is never taken short

Amends §7's bound on a transfer of code, after the amendment of 2026-11-01. Issue #3070, under
#7187's three-minute start limit, whose one exception is a download that shows its progress.

1. **A send that keeps moving runs to its pool's longest code send.** One where nothing moves for
   30 seconds ends, said as stalled, with how much had gone; the start's step line names the cause
   `stalled`. A start's send gives the runner the same 30 seconds to open its code stream. Measured
   (debug, in-process): a first send of 400 MiB in 40 s, of 800 MiB in 79 s, with no byte gap at
   50 ms. Its floor: a link slower than about 4 KiB a second is cut, as Yamux's window comes back
   128 KiB at a time.
2. **How much has gone is said as it goes.** Counted where the window writes the bundle, which
   Yamux's 256 KiB window per stream holds to what the runner has read; no frame carries it.
3. **A fetch back has no stall bound.** The runner opens its stream before it bundles, so a large
   repository's first byte may come long after; it stays under its own bound, as before.
4. **A send given up on is never taken short.** The window names its bundle's length in the send
   (`held.bytes`, session protocol 1.103), and a host takes nothing from a stream that ends short
   of it: a send given up on resets its stream, and Yamux reads a reset as an end. Where no length
   reaches the host, git's own check of the pack is the guard and refuses a bundle cut short: a
   host before 1.103 ignores the field, and a relay before 1.103 on the way drops it as it reads
   the send and sends it on.
