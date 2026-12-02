# Amended for #8630, a browser's link is let go of as it ends, 2026-12-02

This settles what the amendment for #8549 (2026-12-02) left open in D-8549-2's last bullet and
in the hand-over of a fetch's host to the put back.

1. **A link of a pool no workspace runs on now that a browser was taken back over is let go of once
   the last such browser ends** (#8630 a). The routing keeps each browser the put back took back,
   by its program, with the pool and the name its link reaches the runner as, and the host of that
   link the put back held. The window's word that a browser's engine ended
   (`chatbrowsers::engine_ended`, the host's own end of the program, #2385) tells the routing too
   (`SessionHost::a_browser_ended`). Once no browser goes on over a link, its host is let go of
   under D-8533-2's guard, and forgotten where it is still the routing's. A browser heard to end
   while the put back is under way holds no link: the put back keeps none for it. A host a fetch
   made after the put back, over a link a browser goes on over, is kept with that browser's hosts
   in the same way, and let go of with them. A browser left running for want of a driver is not
   followed by the window, so its link is still held until the window quits (#8680). That replaces
   D-8549-2's "for as long as the window runs". *D-8630-1, decided in implementation.*

2. **The put back reads each runner of a pool no workspace runs on now once** (#8630 b). The
   restart notes each such pool as it asks, and each of its runners whose read found browsers. A
   read that found none, or could not say, lists nothing twice, so that runner is read again.
   `browsers_left` does not read one of those again through a host a fetch made since, the pool's
   own or one asked of a draining runner, so no browser is taken back or ended twice. *D-8630-2,
   decided in implementation.*

3. **A fetch hands each host it made to the put back under way, one asked of a draining runner
   too** (#8630 c). D-8549-2 handed over only the pool's own host. The put back lets each go
   once it has said what it took back, unless a browser was taken back over its link (then 1
   holds). `browsers_left` no longer takes a host asked of a draining runner of a pool no
   workspace runs on now from the routing, so a fetch that ends after the put back has read what
   was left still finds the host it made. *D-8630-3, decided in implementation.*

The lock order is unchanged: the fetch lock, then the pool's lock. The list of browsers over a
link is taken before every other list of the put back (the browsers that ended meanwhile, what the
put back made, the runners read at the ask, the hosts held for browsers), and nothing takes them
the other way.
