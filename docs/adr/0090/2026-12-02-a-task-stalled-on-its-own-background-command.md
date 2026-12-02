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
time of its own, so it is left out. With nothing heard from such a task for **20 minutes**
(`silence::NO_OUTPUT_AFTER`), and no new output from its commands, it is noted as having **no
output**. That is all purlis knows: it does not say the task stalled.

- The task's row in its asking chat's list, and a wait on it that runs out, say
  `no output for N min` in place of `waiting on its own work`.
- The chat that asked gets one note in purlis's words, as a quiet note goes (D-6). It says that
  the command may have ended without waking the chat and that `dispatch_tell` wakes it.
- The task's tab shows a Notice in plain words of its own (`silence::Note::in_window`): that the
  task has printed nothing while waiting on a background command, that the command may have
  ended without waking it, and to send it a message. It names no tool. Neither ends anything.
- Anything heard from the task, or new output from its command, starts a new stretch and takes
  the word and the Notice down.

**Output counts as activity, by its file's time of change.** A background command's output
file is the one Claude Code named for it as the tool started it (#5750), and it is read only
where it is that conversation's own (`ownwork::last::own_file`). Its time of change is read and
nothing it holds, so a build that keeps writing is never noted, and this reads no harness
output to decide anything (ADR 0076).

**A command that sends its output to a file.** Tasks routinely run
`cargo test … > <scratchpad>/out.txt 2>&1` in the background, which leaves the harness's file
still. So the harness's record of the command line is read for its redirections
(`ownwork::last::shell_wrote_at`): a target written out as an absolute path, with nothing for the
shell to expand, whose real path is a regular file in the conversation's `scratchpad` or in the
temporary folder the chat's confinement made, has its time of change read as well, and nothing
it holds. A target named through a variable (`$SCRATCH/out.txt`) cannot be read this way; the
20 minutes and the plain wording are what cover it.

**Not chosen: waking the chat by itself.** Nothing tells purlis that the command ended, so a
wake would be a guess, typed into a chat that may still have work running. The note leaves that
call to the chat that asked. The 20 minutes is a constant, not a `[dispatch]` setting, until
someone needs it to be one.
