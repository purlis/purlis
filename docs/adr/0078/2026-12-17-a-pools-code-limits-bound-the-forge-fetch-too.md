# Amended 2026-12-17: a pool's code limits bound a forge fetch too

*Built by G3c (#9365) of the code-to-runners effort (#9337), under its decisions D4.7, D4.8 and
D14.*

The amendment of 2026-11-01 (a send of code follows its pool's limits), item 1, begins:

> `codeSize` and `codeSendTime` hold a send to a runner, on both ends

Since a runner's host may fetch history from a forge (the amendment of 2026-12-16), they hold that
fetch too.

1. **`codeSize`** is the most the host takes from the forge. A download past it ends and is
   removed, the clone goes over the link, and no larger limit is offered for the fetch: the link's
   send offers one only where it is over too. A fetch that asks a second time, for where the
   branch met a tip the forge did not serve, is given only what the first left of it, so the two
   together stay within it.
2. **`codeSendTime`** is the fetch's own clock. The send over the link starts its clock after the
   fetch, so a fetch that fails takes nothing from it. A second ask, as in item 1, has only what
   the first left of it.
3. **A failure costs only that start.** Whatever goes wrong with a fetch, the clone goes over the
   link, and the forge stays off for that pool and host for fifteen minutes.
4. **Every fetch leaves a line** in the desktop's log: pool, runner, repository, commits asked and
   held, and how it ended.
