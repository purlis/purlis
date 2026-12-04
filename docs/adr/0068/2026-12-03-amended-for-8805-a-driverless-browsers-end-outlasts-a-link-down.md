# Amended for #8805, a driverless browser's end outlasts a link down, 2026-12-03

Follow-ups from the review of #8782, which settled D-8733-1 to D-8733-3. D-8733-3 said that "a
link down for a moment is not the program's end", but the behaviour did not match. With no link
open, the end was never followed. With a link open, the link's end told the follower
(`Ending::WithTheHost`), and `SessionHost::when_a_program_ends` passed that on as the program's
end. Each case left a link held until the window quit, or let it go while a browser still ran
over it.

1. **An end followed while no link of the project is open is followed over the next link opened**
   (#8805). `SessionHost::when_a_program_ends` still never holds or dials a link for it (D-8733-3).
   It waits for the next link that something else opens for the project
   (`Connection::once_linked`) and follows the end over that one. A link that has ended is not
   open. A follower that asks over a link that has just ended is told at once, as for every
   program on that link, and never waits on a link that is gone. A link its host let go of is
   no longer handed out: the next ask for the project's link dials a new one in its place
   (`Connection::of_project`), where before every ask got the link that had ended. Only an ask
   that may wait dials (a start, a fetch, a hold); one that waits for nothing gets no link. One
   ask dials once, so a host that keeps letting links go is dialled no more often than it is
   asked, and needs no backoff of its own. When the pool is removed, no link to it is opened
   again, so a follower still waiting for one is told the program ended. When a runner goes, only
   a follower that waits after a link to that runner is told, whether or not the window still
   held that link: one whose program runs on a runner still kept waits on. *D-8805-1, decided in
   implementation.*

2. **A follower is told an end the link heard before it asked, even one the link no longer keeps**
   (#8805). Past `MOST_UNCLAIMED_ENDS` the link lets go of the oldest end it kept for nobody
   (D-8733-2). The follower of that program then waited forever. As it follows the end, it also
   asks the host for the project's programs (`ProgramsOf`), once the project is held on that
   link (`HostLink::once_held`), since a host answers nothing of a project it does not hold. It
   is told the program ended if the host lists it with an exit, or does not list it where the
   host lists every program it holds for the window: a link of 1.39 or later that is not relayed
   or that the window named itself on. There a program left out is one the host closed,
   hibernated, or forgot as it quit or started again, and tells no new link of. Elsewhere it is
   not known to have ended, and nothing is told: a host lists nothing to a link it does not know
   the window of, and no browser to an older window, so a browser it leaves out may still run,
   and counting it ended would let its link go under it. *D-8805-2, decided in
   implementation.*

3. **A link down for a moment is not the program's end; a link that ends for good is**
   (#8805). This makes D-8733-3's words true and narrows D-8680-1's "the link's own end, with
   its host, counts as the browser's end" for the routing's follower. A link that ends because
   its host let it go is "down for a moment": the program may still run where the next link
   reaches it. The follower is not told, and the end is followed over the next link opened, as
   in 1. A link ends for good when the window ended it (`HostLink::end`, as a removal or a
   let-go does), its runner went, its pool was forgotten, or purlis left its runner behind on
   another Docker engine. Then the follower is told, since no link will reach that program
   again. A host that stays on a draining runner reaches it over that one link alone. The
   project's next link reaches the pool's runner now, so the end of a link that host stays on
   is the end there. The behaviour now follows the ADR's words, because those words keep a link
   held only while a browser may still run over it. Counting every link's end as the program's
   would let a link go while a browser still ran over it, which is what D-8733-3 was written to
   prevent.
   The window's own follower of a browser it drives is unchanged. It still says a crash when the
   link ends, and the put back takes the browser back after a restart. *D-8805-3, decided in
   implementation.*
