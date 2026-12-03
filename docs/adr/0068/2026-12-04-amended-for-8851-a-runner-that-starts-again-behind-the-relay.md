# Amended for #8851, a runner that starts again behind the relay, 2026-12-04

Follow-ups from the third review of #8816, which settled D-8805-1 to D-8805-3.

1. **A followed end is asked of the host again as a relayed link comes back** (#8851). D-8805-2
   asked the host for the project's programs (`ProgramsOf`) once for each link, as the project
   was held on it. A pool's link is relayed, and this machine's relay keeps it up while its
   runner goes and comes back (`LinkDown`, then `LinkBack`), holding each project on the new
   link to the runner before it says `LinkBack`. Since the link never ended, the end was not
   followed over a new link. A runner whose container started again forgot the browser and told
   no link of its end, so its follower waited until the window quit, and the link stayed held.
   Now each link keeps the ends followed over it until each is told (`AskedOfTheHost`). As the
   link comes back, its host is asked again of every one whose project it holds, and as a
   project is held on it anew, after `NotHeld`, of every one of that project. What the host
   answers is read as D-8805-2 reads it. A host that refused the ask, or did not answer it, is
   asked again at the next of these, where before it was never asked again. *D-8851-1,
   decided in implementation.*

2. **A link that has ended is handed out as open no more, and a follower whose connection has
   gone is told** (#8851). D-8805-1 stopped an ask that dials from getting a link its host let
   go of, but the looks that only read the link open now (`Connection::held_link_of`,
   `link_open_now`) still answered it, and so did a link a host stays on after it ended. Those
   now answer none, as no program is reached over such a link. A follower that waits for the
   project's next link on a connection that has gone is told its program ended. No link of
   that connection opens again, and it had waited until the window quit. A follower that never
   followed over any link names no runner. It is still not told when its runner goes, which is
   #8875. *D-8851-2, decided in implementation.*
