# Amended for #8875, a follower with no link waits after the runner that listed it, 2026-12-04

This settles what D-8851-2 left open: "A follower that never followed over any link names no
runner. It is still not told when its runner goes, which is #8875."

1. **A driverless browser's follower waits after the runner its listing reached** (#8875). The put
   back lists each browser over a link to the pool's runner at that moment. The host keeps the
   runner that link reached with the browsers it lists (`LeftBrowser::listed_on`, as
   `HostLink::reached_runner` names it). `SessionHost::when_a_program_ends` takes that runner, and
   a follower that finds no link open waits after it (`Connection::once_linked`). When that runner
   goes, the follower is told, as D-8805-1 tells one that waits after a link to it. A follower
   that does follow over a link names that link's runner, as before. A host that named no runner
   leaves the follower naming none, and it waits on.

   The runner is not read from the roster as the follower starts. The pool's runner may have been
   made again since the listing, and a browser on the runner still kept would be counted as
   ended, its link let go while it runs (D-8733-3). Telling every follower with no runner when
   any runner of the pool goes would do the same. *D-8875-1, decided in implementation.*
