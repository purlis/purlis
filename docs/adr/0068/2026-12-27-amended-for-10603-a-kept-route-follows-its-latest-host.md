# Amended for #10603, a kept route follows its latest host, 2026-12-27

Three follow-ups to [the amendment for #10464 and
#10465](2026-12-26-amended-for-10464-and-10465-what-a-chat-that-outlives-its-host-keeps.md), whose
other items stand. Each is **decided in implementation** (D-10603-1 to D-10603-3).

1. **A route of the host's own is never wider than it was just before the restart**, where item 4
   there held it to what it was as the chat started. The host that opens it again hands the next one
   the repos it serves now and every branch protected so far. So a repo the credential lost at one
   restart is not back at the next, and a branch protected at one stays protected. One that could not
   be opened again stays closed at every later restart too, until the chat is started again, also
   where its credential could not be read for that one restart. What is handed on is written down as
   the chat is taken back, not when the host next looks at what has changed. *D-10603-1.*
2. **A sweep leaves the route of a chat whose program still runs**, which ends the limit item 7 there
   named. As a host first has a chat kept past it, it notes the chat's program in each folder of its
   route (`used-by`), beside the note of the host that holds it. Between a host's crash and its next
   start that program is what still runs, because the service manager holds its terminal, and it ends
   when the service manager lets go. A program the next host ends, having not taken it back, holds
   nothing from then on, so that host's own sweep takes its route though it may still be going. That
   is said only of a process the kernel says is still the one started, and only of `used-by`: after a
   crash or a reboot the number written down may be another purlis's by now, and what that one made
   or holds stays.
   *Rejected:* asking systemd whether the host's unit still stands.
   Every purlis that sweeps would have to ask it, and a unit that runs says nothing of which chats
   its host took back. *D-10603-2.*
3. **A session that ended and went on is not over** (item 9 there). Where a chat says its session is
   over and then begins another, or a turn, in the same run, an end whose exit code is lost is a
   failure, as it is on the chats' board. A compaction begins no session. *D-10603-3.*
