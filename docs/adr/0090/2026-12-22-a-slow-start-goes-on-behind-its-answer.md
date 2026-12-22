# Amended 2026-12-22: a slow start goes on behind its command's answer (#10245)

**The problem.** A dispatch's command was answered only once its chat ran. With a branch folder to
cut, or a pool to start on, that takes minutes: the command gave up first, and the asking chat could
not say whether its task had started.

**What changes.**

- A dispatch that cuts a branch folder or starts on a pool is decided and started off the thread
  that answers its command. The command still waits for the decision, so every refusal and every hold
  is answered on it as before. Once the dispatch is let through, the command waits 5 seconds for the
  start to end, and then answers that the task is being started, with its number.
- The end of such a start is told to the asking chat on a later turn, by the words a start the person
  approved already had: each stage, then that it started, or its failed row and report. One lock
  decides whether the command or a later word tells it, so it is told once.
- A start whose chat is told its stages waits on a runner that keeps its link and does not answer,
  for 5 minutes in all, and says the pool is busy. A command, a handoff and a launch still give up at
  the pool's answer wait.

**What stays.** The same function decides a dispatch, against the same limits, grants and locks, and
its slot is held from the decision until its start ends. Nothing is started that was not let
through, and a start's program is asked for once. A start that fails takes back its own folder by
git's own unforced removal: a folder with anything new or edited in it is kept.
