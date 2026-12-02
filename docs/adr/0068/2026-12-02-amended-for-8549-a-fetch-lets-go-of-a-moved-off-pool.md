# Amended for #8549, a fetch lets go of the moved-off pool it reached, 2026-12-02

This settles what clause 3 of the amendment for #8533 (2026-12-01) left open. A fetch that ran
after the put back, for a pool no workspace runs on now that a closed chat still owed branches
from, made the pool's host again, and that host kept its link until the window quit. It no
longer does.

1. **Each host a fetch made to reach a pool no workspace runs on now is let go of once that
   fetch is done** (#8549), as D-8533-1 lets go of what the put back made. The fetch notes which
   hosts of the pool the routing held before it ran: the pool's own, and each one asked of a
   draining runner. Once every owed workspace of that pool has been fetched, each host the fetch
   made is let go of, and forgotten where it is still the routing's. A host held before the fetch
   is not the fetch's to let go of: a chat's, one a browser was taken back to, one a start or a
   move made. A fetch that failed lets go all the same. What it still owes is fetched again next
   time, over a host made again. *D-8549-1, decided in implementation.*

2. **D-8533-2's guard holds, link by link, and it now knows browsers** (#8549's review). A link
   is not let go of, by a fetch or by the put back, while any of these may run over it:
   - **A live chat, a move or a start** (`a_chat_may_run_over`). A start that took the host the
     fetch made is one of these.
   - **The put back, from the restart's ask until it has said which browsers it took back.**
     Every link of a pool no workspace runs on now counts as used for that span. A fetch that
     made the pool's host before the restart asked the pool hands that host to the put back,
     which may take a browser back over it.
   - **A browser the put back took back**, or left running for want of a driver. The link it was
     found on, by the pool's name or `<pool>/<runner>`, counts as used for as long as the window
     runs, since nothing tells the routing when that browser ends. That pool's runner may then
     stay linked until the window quits, as before #8533.

   The fetch already holds the fetch lock, so the check and the let-go each run under the pool's
   lock inside it. That is the order D-8533-2 keeps: the fetch lock, then the pool's lock. A chat
   that stayed on a draining runner keeps that runner's link, and the pool's runner now, which the
   fetch reached, is let go of. *D-8549-2, decided in implementation, widened by the review.*
