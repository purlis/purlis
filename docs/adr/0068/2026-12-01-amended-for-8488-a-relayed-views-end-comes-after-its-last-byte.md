# Amended for #8488, a relayed view's end comes after its last byte, 2026-12-01

This adds to the 2026-10-20 amendment for #2679, which has a host relay a window's link to a
runner and join each view's stream the runner opens to a stream on the window's link.

1. **The relay tells the window a view ended only after that view's stream has sent it its last
   byte.** A host opens a view's stream before it answers `attach_view`, and says `view_ended`
   once the stream has sent the view's last bytes and closed. For a program that has already
   ended, that is at once. The relay read the view's streams and the runner's pushes on two
   tasks. When the end was handled first, the relay forgot the view before its stream was
   joined, let the stream go, and the window waited for a view that never came (#8488). Now an
   end waits until two things hold: no stream accepted before it is still unread for the view
   it is of, and each stream of its own view has sent the window everything the runner sent on
   it and been shut. A stream parked for its attach's answer is not waited for. *D-8488-1,
   decided in implementation.*
2. **The relay no longer passes `view_ended` on in the order the runner pushed it.** Other
   pushes (events, `ended`, sandbox words) still go to the window in the runner's order. A
   view's end may be overtaken by pushes the runner sent after it, for as long as its streams
   take to settle, and for `PARKED_FOR` (30 seconds) at the most. After that it is told all the
   same, so a stream that never settles holds no end for ever. Nothing in the window reads a
   view's end in order with other pushes: it marks that view, and finishes it once its stream
   has drained. *D-8488-2, decided in implementation.*
3. **An end the runner says before the relay has read its attach's answer is kept for that
   answer**, and told after the view's stream, as above. Before, the relay dropped it, and the
   window never heard the view ended. One whose answer never comes is let go of after
   `PARKED_FOR`, as a parked stream is. *D-8488-3, decided in implementation.*
4. **A link to the runner that ends loses no view's end.** The relay counts a link as ended, and
   lets it go, only once every end the runner pushed on it has been taken to be told. Ends
   already waiting for their streams carry on after the link is let go of. *D-8488-4, decided
   in implementation.*

The window's own side is unchanged: it still drops a `view_ended` read before it has the
attach's answer (#8535).
