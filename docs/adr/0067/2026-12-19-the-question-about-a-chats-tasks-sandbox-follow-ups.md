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
  then audited, then kept, all under one hold. An answer refused because the list changed writes
  no audit, and an audit the log refuses keeps no answer.
- **An answer names tasks by number.** The question lists each waiting task with its number in
  the question and the start of its brief, so two tasks of one name can be told apart. An answer
  sends the numbers it was shown. A task that joins under a name already listed is marked new.
- **Tasks that inherited leave with their root.** When a root's run ends, the tasks that
  inherited from it are forgotten too, so no later run under one of their numbers reads it.
- **A failed restart ends the answer.** If a root's program ends while a restart of it is under
  way, and that restart fails before it takes the chat's place, the answer ends when the restart
  gives up, as it would have at the program's end.
- **A waiting task is in its asking chat's list.** `purlis dispatch list` shows it with no chat
  number, since no chat has started for it. A wait or a cancel cannot reach it yet (#9842 left
  this for a ticket of its own).
- **The audit of a passed-on start names the asking task** as well as the root, since below the
  root the two differ.
