# Amended for #8506 and #8507, the browsers a restart's put back still missed, 2026-12-01

This adds to the 2026-12-01 amendment for #8484 and #8485, and closes the case its D-8484-1 left
open.

1. **A browser on a runner that began to drain during the put back is taken back or ended there**
   (#8506). A chat started during the put back, just as the pool's runner began to drain, moves
   the project's next chats to the pool's runner now, and the host routing held stays on the
   draining runner with its link, which holds the pool's name. That host now names its browsers
   by the runner its link reached, `<pool>/<runner>`, as a host a restart asked does. The window's
   browsers take one back, or end it, over a link already open to that runner under either name,
   the pool's left on the draining runner among them, before dialling one under the runner's own
   name, which the relay refuses while the pool's link holds that name (#4271). Only a host whose
   link named no runner, one before 1.48 (#3417), is still left out with a warning: nothing says
   which runner its browsers run on, and a close under the pool's name would reach its runner now.
   *D-8506-1, decided in implementation.*

2. **A restart asks each pool the project was linked to, though no workspace runs on it now**
   (#8507). Which pools to ask beside those the settings name is read from the names the window
   keeps for the project's links (`window-names.json`, #2623): one is minted for a project's link
   to a pool the first time one opens there, and only a link under it takes back what was started
   over it. So a pool with no name kept for the project holds nothing the window could take back,
   and is not asked, and no new record is kept. Each such pool is asked as D-8485-1 asks one no
   chat came back on: only where its runner runs now, read without waking it, with each of its
   draining runners that runs, all at once with the rest. It is asked through a host of its own,
   so no chat starts there and none it runs is closed: only its browsers are handed to the put
   back, and a chat kept there is settled as before (#4590). What each such runner left is read
   as it is asked, so one not reached adds its own wait alone, and a runner that left nothing, the
   pool's or a draining one, is let go of then, so it may suspend. One that left a browser keeps
   the link that browser goes on over, for as long as the window runs, even where the put back
   then ends the browser rather than take it back: which it does is decided after routing has
   handed it over, by what the window opens again, and the next restart, finding nothing there,
   lets the runner go. A name let go of, past the 256 roots kept or as the project is
   forgotten (#2738), leaves its pool unasked, as it leaves its chats untaken. *D-8507-1, decided
   in implementation.*
