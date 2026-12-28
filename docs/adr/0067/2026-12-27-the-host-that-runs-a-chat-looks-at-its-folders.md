# Amended 2026-12-27 (§5, class 5): the host that runs a chat looks at its folders

*For #10542. Extends the look of the amendment of 2026-11-05 to the chats of a runner and of a native
host, and replaces what item 3 of the amendment of 2026-12-25 on a project's declared tools says of
them. The author's decisions in implementation, for the person to rule on in the pull request.*

**Why.** The look at the end of a turn ran in the desktop app, for the chats it runs itself. A chat on
a runner or a native host has its folders on that machine, where the app cannot look.

1. **The host that runs the chat takes the same look**, with the same names, the same bounds and the
   same code (`purlis_core::sandbox::arrived`): a native SSH host, and a container's runner, Docker's or
   a cluster's. It records the folders as it composes a sandboxed chat's start, and looks as its hook
   channel hears the turn end. A sandboxed chat that ran on while its host was replaced is looked at
   as the project's channel opens too, since a turn may have ended meanwhile. Links into cargo's
   folders, into mise's and into a `node_modules` are among what it finds, as on the desktop.
2. **What it finds is written in that host's own event log**, as `trust.sandbox.arrived`, before it
   counts as told. A look whose finding could not be written tells it at the next turn's end. The event
   holds paths and no contents, the project's id and folder there, and is split where the paths are many.
3. **The window reads it over the link, from the cursor it keeps** for that runner's skill runs. So what
   is found while the link is down, or while no window is open, is told once the project is next held
   there. It is not copied into the desktop's event log (ADR 0078 §7). The cursor never moves past a
   finding the project did not keep: the project is told from there again at its next hold. Findings
   that wait for a hold are held apart from skill runs, so no number of those takes their place.
4. **The person sees the same Notice**, one a chat, which says on which pool each path is. Put away takes
   it back. A name that is put away and then replaced by another thing is told again.
5. **A host's event is its own word.** The window keeps its paths as text, within bounds, never opens
   one, and says the check is incomplete where it left something out. It takes a finding only for the
   project the event names.
6. **A check that is not complete is told as one**, on the same Notice, and never passed over. The
   host says so, once until a look is whole, for a sandboxed chat it has no record of, for one whose
   last start it could not record, and for a look that failed. The window says so of each sandboxed
   chat it has on a pool where lines of that pool's event log were not kept for it to read, since a
   finding may have been among them.
7. **What the desktop sends is not told.** A folder the host makes for code its desktop sent is noted as
   purlis's own, as a clone is. One that was there before is not, since a chat may have written in it.

**What differs from a chat of the desktop's own.**

- A path that is gone since stays on the Notice until it is put away: the host tells what it finds, and
  not what has gone.
- A finding goes with the host's event log. Where the log let go of old events before the window read
  them, the chats this window still has there say that their check is incomplete; a chat closed by then
  says nothing. Where a runner is made again first, its log starts again, and nothing is said.
- A chat that was running when its host was updated to this version has no record of what was there at
  its start. Its check is told as incomplete, and it is looked at from its next start on.
- A host on an earlier purlis takes no look, and the window does not say so.
- A sandboxed chat whose id its host does not know is named in the host's own log alone.
