# Amended for #8533, a moved-off pool is let go of once the put back ends its browsers, 2026-12-01

This changes one clause of D-8507-1 (the 2026-12-01 amendment for #8506 and #8507): a runner of a
pool no workspace runs on now that left a browser no longer keeps its link for as long as the
window runs when the put back ends that browser.

1. **The put back says which left browsers it took back, and a moved-off pool's runner whose every
   browser it ended is let go of then** (#8533). The routing holds the host it asked such a runner
   through, the pool's or a draining one's, with the browsers it left, until the put back has
   decided each: taken back, or ended. It is told the ones taken back
   (`SessionHost::browsers_put_back`), after every end it asked for has been answered, since an end
   is a call over that link. A runner none was taken back from is let go of as one that left
   nothing is, so it may suspend. One a browser was taken back from keeps the link the browser
   goes on over, as before. An end that failed lets the runner go all the same: nothing tries it
   again over that link, and the next restart, which finds the browser there still, asks again.
   *D-8533-1, decided in implementation.*

2. **No link a live chat may run over is let go of** (#8524's review). Letting go ends the
   window's link for the project to that pool, which any host of the pool shares. So a runner is
   not let go of where the routing holds a host of its pool by then: one a chat came back on (such
   a pool is never asked through a host of its own), one a chat was started on during the put back
   by the person's choice of pool, or one left on a draining runner a chat stayed on. The check and
   the let-go are made under the pool's lock a start holds while it makes the pool's host, so no
   start slips between them. This keeps more links than it needs to, a pool's runner beside a
   draining one a chat came back on among them, and the next restart lets those go. A put back
   with no browser driver ends nothing, so it lets nothing go either. *D-8533-2, decided in
   implementation.*
