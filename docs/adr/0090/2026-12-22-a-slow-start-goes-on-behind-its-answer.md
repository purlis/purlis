# Amended 2026-12-22: a slow start goes on behind its command's answer (#10245)

**The problem.** A dispatch's command was answered only once its chat ran. With a branch folder to
cut, or a pool to start on, that takes minutes: the command gave up first, and the asking chat could
not say whether its task had started.

**What changes.**

- A dispatch that cuts a branch folder or starts on a pool is decided and started off the thread
  that answers its command. The command still waits for the decision, so every refusal and every hold
  is answered on it as before. The command waits 5 seconds from the ask, and longer only while the
  dispatch is not decided yet. Where it was let through and its start has not ended by then, the
  answer is that the task is being started, with its number.
- The end of such a start is told to the asking chat on a later turn, by the words a start the person
  approved already had: each stage, then that it started, or its failed row and report. One lock
  decides whether the command or a later word tells it, so it is told once.
- Until that end is told, the start is in the project's record of what waits and starts. So where
  purlis stops in the middle, the next launch tells the asking chat that it was lost.
- A start refused because the asking chat is being stopped is no failed task, late as at once: it
  leaves no row and raises no flag.
- A start whose chat is told its stages waits up to 5 minutes for each answer of a runner that keeps
  its link, as it holds the project there and starts the program, and says the pool is busy. Its
  other calls to the runner, the profile's among them, keep their own limits. A command,
  a handoff and a launch still give up at the pool's answer wait.

**What stays.** The same function decides a dispatch, against the same limits, grants and locks, and
its slot is held from the decision until its start ends. Nothing is started that was not let
through, and a start's program is asked for once. A start that fails takes back its own folder by
git's own unforced removal: a folder with anything new or edited in it is kept.
