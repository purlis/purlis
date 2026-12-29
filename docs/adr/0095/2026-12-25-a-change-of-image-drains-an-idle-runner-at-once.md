# Amended 2026-12-25: a change of a pool's image drains an idle old runner at once

**Built by #10410.** It leaves the person's ruling of 2026-10-30 (*one runner holds a sign-in at a
time*, [2026-10-30](2026-10-30-a-sign-in-follows-a-pools-runner-only-once-the-old-one-is-idle.md))
as it is. Items 1 to 4 are *decided in implementation, to be confirmed* (D-10410-1 to D-10410-4).

**Why.** A change of what a pool runs makes a runner with a home of its own, as an update does, and
the old runner's sign-ins follow as it drains. Nothing began that drain: it waited for the next
look, which comes every five minutes. So a chat started just after the change was refused as not
signed in, even where no chat had run on the old runner for hours.

1. **The change looks at the old runner itself, before it says it is done.** The look is the
   timer's own, for that pool alone: with no chat and no work left to bring back, the old runner's
   code is seeded, its sign-ins are carried, and it is removed. One that is kept, for any reason a
   look keeps it, is left to the timer, and the change is done all the same.
2. **One look at a runner at a time.** Two looks at once would each seed from it and drain it, and
   the second would remove the home the first still reads. The second waits, then reads again
   whether the runner is still there.
3. **No look removes a runner under a sign-in the window drives.** A sign-in is not a chat, so the
   runner does not count it, and a look at once would end one the person had just begun. One done in
   a terminal is not counted: the window knows it only by its tab, and a tab left open would keep
   the old runner, and its sign-ins, for as long.
4. **The window says beforehand when sign-ins move, and why not sooner.** While the old runner has
   anything left to finish or bring back (chats, work to fetch, conversations it is held for), its
   sign-ins stay with it, since a copy would leave two runners holding one sign-in. What a carry
   refuses is as before: a chat that ran on either runner without the sandbox, an old runner not
   known to be made since that was marked, or images of different users. The window names the first.
