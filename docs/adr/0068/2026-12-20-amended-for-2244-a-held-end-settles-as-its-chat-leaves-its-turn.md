# Amended for #2244: a held end settles as its chat leaves its turn, a line is moved once, and a wait on a chat's own work lapses with no window, 2026-12-20

This note follows the
[amendment of 2026-12-19 for #2244](2026-12-19-amended-for-2244-with-no-window-the-host-holds-an-end-of-turn.md).
Item 1 replaces that note's item 4 (*D-2244-4*) where it lists the lines that settle the board.
Items 2 and 3 add to it. Every other item of both notes stands. Each point is **decided in
implementation, to be confirmed**.

1. **The board settles when a chat leaves its turn, whatever line it leaves on.** A task's end
   is held on its dispatcher only while that dispatcher is in a turn (*D-2244-2*), so what can
   release that end is the dispatcher's state leaving `running`. The host no longer lists the
   hooks that do this (`Stop` and `Notification`). Other lines also end a turn: a `StopFailure`
   when an API error ends it, a `SessionStart` of a clear or a resume in the middle of it, and a
   `SessionEnd`. Each of these used to leave the task's end held until the dispatcher's program
   ended. The record is still read for a chat's own end only on a `Stop` or a `Notification`, as
   the window reads it (#1491), so an end of turn on an API error is still the person's.
   *D-2244-10.*
2. **A line the window moved on before it went is not heard again.** The window makes its move
   for a line on its own board and tells the host before it replies. If the window goes between
   the two, the host's board already has that move. Hearing the line a second time
   (`Keeping::unheard`, #2006) would make it again: a refused commit would be raised twice, or a
   background turn would be read as the person's reply. The host keeps each report and refused
   commit it hands on until the window replies or the wait for that reply runs out, and marks
   the one each told move was made for. A line whose reply did not come in time is no longer
   kept: a window that is only slow still moves its own board for it and tells the host. As the
   window goes, the host finds each unreplied line by the number it was handed on as, not by
   its words, so two lines with the same words never stand in for each other. It hears an
   unreplied line only if the window never moved on it. There is no session protocol change.
   *D-2244-11.*
3. **With no window, the host ends a wait on a chat's own work on time.** A turn that ends on
   work of its own with a limit (#3878) was ended on time only by the window's timer, so with no
   window it never lapsed. The host now keeps one timer for each such wait while no window holds
   the project. When the timer is due, the wait lapses on its board, read with what the chat
   waits on by the reopen record. A window that takes the board times the waits itself, as
   before, and the host hands them back to its own timers when that window goes. A line handed
   on says whether a window took it, but that counts only if no window took the board or went
   while it was handed on. A window that goes during a hand-off therefore leaves the waits to
   the host. *D-2244-12.*
