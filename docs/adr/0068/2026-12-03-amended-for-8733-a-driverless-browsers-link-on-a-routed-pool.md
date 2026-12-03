# Amended for #8733, a driverless browser's link on a pool still routed, 2026-12-03

Follow-ups from the review of #8729, which settled D-8680-1. That decision left a browser whose
link no held host holds unfollowed, and so left one case open: a pool a workspace still runs on.

1. **A browser left running for want of a driver on a pool a workspace still runs on has its end
   followed over the routing's own host of its link** (#8733). On such a pool the routing holds
   no host for that browser alone, as the pool's runner is still the workspace's. But the put
   back still counts the browser as going on over its link. Before, nothing followed its end, so
   the routing counted the link as used until the window quit. If the workspace then moved off
   the pool, no host a fetch made over that link was ever let go of. The routing now follows the
   end over a host of the link: the one it holds for the browser where there is one, else the
   pool's own host, the host asked of a draining runner, or the host left with chats that stayed
   on that runner. That end is then heard as D-8680-1 hears it. *D-8733-1, decided in
   implementation.*

2. **Past `MOST_UNCLAIMED_ENDS`, only the oldest end the link keeps for nobody is let go of**
   (#8733). Before, the link cleared every end it kept at once. An end heard a moment before its
   follower asked for it was lost with the rest, so D-8680-1's "kept for it" failed under load and
   the link that program ran over stayed held. The bound now lets go of the oldest end alone, so
   an end is lost only once `MOST_UNCLAIMED_ENDS` others have been heard after it and none of them
   has been claimed. A follower asks a moment after the put back, and a window reattaching asks a
   moment after it comes back, so neither waits that long. The same bound now holds the ends a
   window hears as it comes back (`HostLink::ended_before`), which had no bound. *D-8733-2,
   decided in implementation.*

3. **Following a program's end holds and dials nothing** (#8733). A host asked to follow a
   program's end (`SessionHost::when_a_program_ends`) uses the link open for the project now, and
   never holds the project or dials the runner again. Holding the project again would make a link
   to a runner the routing meant to leave. Where no link is open, nothing is followed and the
   follower is never told: a link down for a moment is not the program's end, and counting it as
   one would let a link go while a browser still runs over it. That link is held until the window
   quits, as before #8680. *D-8733-3, decided in implementation.*
