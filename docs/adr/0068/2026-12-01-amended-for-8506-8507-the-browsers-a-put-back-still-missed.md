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
