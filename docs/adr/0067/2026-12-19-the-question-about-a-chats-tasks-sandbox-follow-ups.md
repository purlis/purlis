# Amended 2026-12-19: the question about a chat's tasks' sandbox, follow-ups

*For #9842. Refines the amendment of 2026-12-18 (a chat without the sandbox passes it on to its
own tasks by one answer).*

- **Which policies hold the question.** "A policy that locks the sandbox" was loose. Exactly two
  things hold it: a policy that refuses the opt-out (this machine's or an organisation's policy
  file that forbids it, or a team's `policy = "never"`), and the project's `[policy]` at the
  strict template. Under either, nothing is asked, an answer is refused, and every task starts
  sandboxed.
- **A policy seen forgets the answer.** When either is seen, at a dispatch, an answer or a read
  for the window, every root's answer is forgotten. Lifting the policy later asks again, and never
  brings an old Run back. Tasks still waiting keep their question asked from when it was, so they
  start sandboxed at its lapse.
- **An answer is audited once it is accepted.** The answer is checked against the tasks waiting,
  then audited, then checked again and kept. The audit is written outside the hold, since its
  write may wait on the disk or the session host, and every dispatch reads the question. An
  answer refused because the list changed writes no audit, an audit the log refuses keeps no
  answer, and an answer whose list changed while its audit was written keeps nothing.
- **An answer names tasks by number.** The question lists each waiting task with its number in
  the question and the start of its brief, so two tasks of one name can be told apart. An answer
  sends the numbers it was shown. A task that joins under a name already listed is marked new.
- **Tasks that inherited leave with their root.** When a root's run ends, the tasks that
  inherited from it are forgotten too, so no later run under one of their numbers reads it.
- **A failed restart ends the answer.** If a root's program ends while a restart of it is under
  way, and that restart fails before it takes the chat's place, the answer ends when the restart
  gives up, as it would have at the program's end.
- **A waiting task is in its asking chat's list.** `purlis dispatch list` shows it with no chat
  number, since no chat has started for it, and its row as data carries none. A wait or a cancel
  of chat 0 is refused with "no chat yet". The asking chat cannot cancel it yet: that needs the
  dispatch wire to name a task by something other than its number (#9940).
- **The person can cancel one waiting task.** Each task in the question's list has its own
  Cancel task, on the root's pane and in Asks. That task never starts, its asking chat is told,
  and the others still wait. Nothing is audited, since a cancel lets nothing run. A question
  nobody answered that holds no task after a cancel is asked afresh by the next task.
- **The question is an ask in Asks only while a task waits on it.** Its tasks, a chat's words,
  are listed apart from purlis's question, never spliced into it. A lapsed question with no task
  waiting blocks nothing, so it neither counts in Asks nor notifies. The root's pane still offers
  it, for the tasks after an answer.
- **The audit of a passed-on start names the asking task** as well as the root, since below the
  root the two differ.
