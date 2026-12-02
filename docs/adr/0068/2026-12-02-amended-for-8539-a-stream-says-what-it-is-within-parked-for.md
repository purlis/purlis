# Amended for #8539, a stream says what it is within `PARKED_FOR`, 2026-12-02

This adds to D-8488-1 and D-8488-5 (the amendments of 2026-12-01 and 2026-12-02 for #8488). They
made a view's end on a relayed link wait while any stream accepted on that link is still unread
for the view it is of (`Joins::unread`), for `PARKED_FOR` at the most. The relay read a stream's
kind byte and header with no deadline of its own. So a stream that the other host opened and
never finished identifying stayed unread for as long as it was open. Every view's end on that
link was then held for the full `PARKED_FOR`, one end after another, and the relay never let the
stream go. A runner of this build writes a stream's header as it opens the stream, so it takes a
runner that misbehaves, or a link that stalls mid-header.

1. **A stream says what it is within `PARKED_FOR` of coming, or is let go of.** *D-8539-1,
   decided in implementation.*
   - `join_one` reads a stream's kind byte and header, a view's or a code transfer's, under one
     deadline, `PARKED_FOR` from when the stream is accepted. When the deadline passes, the
     stream is dropped and its `Settling` with it, so `unread` falls and every waiting end is
     woken. An end said while it was unread waits only until that deadline, not a whole
     `PARKED_FOR` of its own.
   - **`PARKED_FOR` is the bound because it is already the link's deadline for hearing
     nothing** (ADR 0078, amended 2026-10-14), and it already bounds every other wait of a
     view's stream here: a parked stream's wait for its attach's answer, and an end's wait for
     its streams. The answer wait was considered and ruled out. It bounds a command's answer,
     not a stream's bytes, and a header has no reason to take longer than a parked stream may
     wait. No named limit is added, so #4275's list is unchanged.
   - A code stream lets its `Settling` go before its header is read, as before, so no end waits
     on it. Its header is still read under the same deadline, so a stalled transfer is not
     kept for ever either.
   - `relay::tests` pins both sides under paused time. A stream that sends one byte and stalls
     is let go of at `PARKED_FOR`, and an end said halfway is told then, not 15 seconds later
     (seen red before the change). A header whose last bytes come 1 ms before the deadline
     still joins its view to the window. A code stream that sends its kind byte and one more,
     then stalls, is let go of at `PARKED_FOR` too. A stream `join_views` accepts, whose join is
     first run halfway, is let go of at the same moment, `PARKED_FOR` after the accept (#8654,
     each seen red: the code branch read with no deadline, and `by` taken at the join's start).
