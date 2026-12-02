# Amended for #8488, a link keeps no order across its streams, 2026-12-02

This changes D-8488-1 (the 2026-12-01 amendment for #8488). That amendment assumed that what a
host sends on one stream of a link reaches the other end before what it sends after it on another
stream. The link does not keep that order. Its multiplexer (yamux 0.14) gives each stream a queue
of its own and writes whichever queue it polls next, and a stream's `shutdown` returns once its
close is queued, not once it is written. Two things followed. The race test of #8523 asserted
that the window reads a view's last byte before its end, and it failed about one run in four when
run alongside other work, both in the merge group of #8547 and here. Looping it also showed a
view lost outright, about one attach in ten thousand: the relay read the attach's answer and the
view's end before the view's stream, told the end, and the stream that came after it was parked
for a view nobody would answer.

5. **No order across a link's streams is relied on, by the relay or by the window.** *D-8488-5,
   decided in implementation.*
   - **The relay waits for an answered view's stream to come before it tells that view's end.**
     A host opens a view's stream before it answers `attach_view` and fails the attach when it
     cannot (`hosting.rs`), so every answered view has a stream. The relay now counts a view as
     settled only once its stream has come, in addition to D-8488-1's conditions (no stream
     unread, none of its own still flowing). It waits for `PARKED_FOR` at most, as before, and
     for no stream at all once the link accepts no more.
   - **The relay still hands a view's end on only after that view's stream has sent its last
     byte and been shut**, as D-8488-1 says. That order holds up to the relay's own link to the
     window, and no further. The window may read the end before the last byte, from a relay just
     as from a host that is not relayed, since a host sends its own `view_ended` after closing
     the view's stream over the same kind of link. D-8488-1's "the relay tells the window a view
     ended only after that view's stream has sent it its last byte" is read that way.
   - **The window finishes a view once it has both the view's end and its drained stream, in
     either order.** It already does for a view it is drawing. #8535 covers a view whose end
     comes before its attach's answer.
   - **The test pins only what holds.** `a_view_of_a_program_that_ended_reaches_the_window_whole_with_its_end`
     (renamed from `..._before_its_end`) asserts that each of two hundred attaches gets the view's
     whole last screen and its end, in either order. The order the relay itself keeps is pinned
     deterministically in `relay::tests`, which also pins the new wait.

Waiting for the link's write instead was ruled out. yamux has no acknowledgement that a frame is
written or read, and waiting for the window to close its side of the stream would change what
the window does and hold every end until it does.
