# Amended for #8484 and #8485, every runner's browsers after a restart, 2026-12-01

This adds to the 2026-12-01 amendment for #3380, whose D-3380-4 has a restarted window take back,
or end, the browsers each pool's current runner answers.

1. **A draining runner's browsers are taken back or ended there too** (#8484). A browser on a
   runner that drains (#4248), which the window reaches through a host kept with the chats that
   stayed there or one a restart asked for its chats (#4271), is handed to the put back named by
   that runner, `<pool>/<runner>`. It is taken back, or closed, over that runner's own link, not
   the pool's, whose runner is another now; its chip and its pool's trust are still the pool's.
   A host a restart asked is kept until the put back has read its browsers, then let go of as
   before; the window's connection to that runner keeps the link a browser taken back there goes
   on over. Left open: a host the window moved off a runner that began to drain during the put
   back itself holds that runner's name on its link, so a browser there is reached by neither
   name; it is not handed over under the pool's, where it would be closed on the wrong runner,
   and a warning names it (#8506). *D-8484-1, decided in implementation.*
2. **A restarted window asks every pool its workspaces run on, and each of its draining runners,
   even when no chat comes back there** (#8485). A pool's host was made only as a chat was routed
   to it, so a browser left on a runner whose chats did not come back (one pinned past its chat,
   or one whose chat's record was not put back) was never asked for. Before what nothing took back
   is closed, the project is held on each such runner, all at once, so one not reached adds only
   its own wait: what it left is taken back or ended with the rest, its chats closed as on any
   pool the settings run a workspace on, and its browsers handed to the put back. A pool's runner
   no chat came back on is asked only where it runs now, read without waking it (a Docker
   runner's container runs, a cluster runner's Claim is not `Idle`): a link would start a
   suspended runner (#2051) and keep it from suspending again, or wait on an idle one, and a
   runner that does not run runs no browser. A draining runner is asked only where it runs, as
   before (#4271). A runner that is not asked, or cannot be reached, keeps what it runs for a
   later restart that finds it running. *D-8485-1, decided in implementation; the running-only
   rule from the review of #8504.*
