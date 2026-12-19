# Amended for #2244: with no window, the host holds an end of turn for what it waits on, 2026-12-19

[#2194's amendment](2026-10-16-amended-for-2194-the-board-is-kept-in-the-session-host.md), item
4, had the host move its board by each line its hooks write while no window holds the project,
"with nothing said of what a chat waits on", so every end of turn was raised for the person. This
note replaces that clause. The rest of item 4 stands, and so does every other item. Each point is
**decided in implementation, to be confirmed**.

1. **The host reads what a chat waits on from the project's reopen record**, the record in which
   the window keeps each chat's task links (`purlis_core::reopen::HandedFrom`). It does not keep a
   second copy of them. It reads the record only for a line that can end the chat's own turn or
   nudge it after one, a `Stop` or a `Notification`, as the window asks, and again as a program
   ends. *D-2244-1.*
2. **What it reads is the window's rule** (#1491), reduced to what these records and the board
   say:
   - **Tasks below still owing their report.** These are found at any depth, down task links only
     and through every task on the way. A task the person asked for from the chat's tab does not
     count, and neither does anything below one. A task is still at work while the host runs its
     program and the board has not seen it end.
   - **A task its dispatcher waits on.** This holds for a task while the chat that dispatched it
     is in a turn, in a program the host runs (#6036). It never holds while that chat's own turn
     has ended, whether that end is held on its tasks or waits on the person. With no window,
     nothing types the dispatcher a line as its task's turn ends. A task held on a dispatcher
     whose end is held on that task would leave two held ends that nothing releases, and neither
     would ever reach the person.

   An end of turn either of these covers is **held**, not raised. *D-2244-2.*
3. **What only the window holds is said as none.** That is a question a task has open with its
   asker, a line of purlis's own about to start a turn, a background turn and a sandbox block's
   Notice. With no window, none of them can move. *D-2244-3.*
4. **The host settles the board where what a held end waits on may have gone.** It does so when
   a program ends with no window there, when a `Stop` or `Notification` is heard with no window
   there, and when the window goes. Each end of turn still held that waits on nothing now is the
   person's. A task that ends may be the last thing the chats above it waited on. A chat that
   ends, or whose own turn ends, is what its tasks' turns waited on. *D-2244-4.*
5. **A window that comes back takes the board whole**, as item 5 says, held ends included. Its own
   records then decide, and it raises a held end only when the task it waits on ends, as it does
   for an end held while it was there. *D-2244-5.*
6. **No session protocol change.** The board's moves and its whole answer are the same. A host
   without this raises every end of turn, as before. *D-2244-6.*
7. **Only a chat whose program the host runs is one a turn waits on.** The host learns which
   ones as it binds each program it starts, and forgets one as its program ends or the chat is
   closed. A chat on a pool, or a remote chat whose vendor reports its state, never reaches
   `KeptBoard::ended` and writes no line to this host. A wait on it would never end, so with no
   window it is no task at work and no dispatcher in a turn. An end of turn that waits only on
   such a chat is the person's. *D-2244-7.*
8. **A task that reported just before the window went owes nothing.** The window writes the
   report into the reopen record as it delivers it, so the record says it was sent. When the
   window goes, the settle raises the dispatcher's held end if nothing else holds it, since no
   window is left to type it the report. A report no window has delivered leaves the record
   saying it is owed. The dispatcher's end then stays held while the task's program runs, and
   the task's own end is the person's, since its dispatcher is not in a turn (item 2).
   *D-2244-8.*
9. **A settle releases an end the window held for its own reasons.** The board does not keep why
   an end was held. An end the window held for a question a task had open with its asker, or for
   a line of purlis's own about to start a turn, is asked again by these records when the window
   goes. It is the person's where nothing here holds it, since none of those can move with no
   window. An end held on the chat's own work stays held, as `Chat::rested` keeps it. A window
   that comes back takes the board as the settle left it. *D-2244-9.*

A project with no reopen record on the host's machine, such as a pool runner's copy, has its board
moved as before.
