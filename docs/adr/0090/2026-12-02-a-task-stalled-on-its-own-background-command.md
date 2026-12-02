# Amended 2026-12-02: a task stalled on a background command of its own (#8623)

**The problem.** A task starts a long build as a background command and ends its turn on it. Its
state is then "waiting on its own work" (ADR 0073, amended 2026-10-29). Claude Code wakes the
chat when the command ends. No hook names that end, because its `TaskCompleted` is for the
items of a task list and not for background commands. When the wake doesn't come (the command
died under load, or the harness never started the turn), the task waited until the wait's
60-minute limit, and in the field for up to 3 hours. Silence (D-6) watched only a running
turn, so nobody heard of it until the chat that asked looked by hand.

**What changes.** Silence also watches a task whose turn ended waiting on background commands
of its own and on nothing else: no helper, workflow or monitor, and no wake-up
(`OwnWork::on_commands_alone`). Each of those ends by itself, is heard working, or is due at a
time of its own, so it is left out. With nothing heard from such a task for **10 minutes**
(`silence::STALLED_AFTER`), and no new output from its commands, it is **stalled**:

- The task's row in its asking chat's list, and a wait on it that runs out, say
  `stalled: no activity for N min` in place of `waiting on its own work`.
- The chat that asked gets one note in purlis's words, as a quiet note goes (D-6), and the
  task's tab shows it as a Notice. The note says that the command may have ended without waking
  the chat and that a tell wakes it. It ends nothing.
- Anything heard from the task, or new output from its command, starts a new stretch and takes
  the stalled word and the Notice down.

**Output counts as activity, by its file's time of change.** A background command's output
file is the one Claude Code named for it as the tool started it (#5750), and it is read only
where it is that conversation's own (`ownwork::last::own_file`). Its time of change is read and
nothing it holds, so a build that keeps writing is never stalled, and this reads no harness
output to decide anything (ADR 0076).

**Not chosen: waking the chat by itself.** Nothing tells purlis that the command ended, so a
wake would be a guess, typed into a chat that may still have work running. The note leaves that
call to the chat that asked. The 10 minutes is a constant, not a `[dispatch]` setting, until
someone needs it to be one.
