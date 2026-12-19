# Amended 2026-12-19: a chat cancels its own task waiting on the question

*For #9940. Refines the amendment of the same day (the question about a chat's tasks' sandbox,
follow-ups), which left the asking chat without a cancel.*

- **A waiting task has a number for its asking chat.** Its row in `purlis dispatch list` carries
  its number in the question (`waiting`), beside "no chat yet". It still has no chat number, and
  a wait or a cancel of chat 0 is still refused.
- **The asking chat cancels it by that number.** `purlis dispatch cancel --waiting <number>`, or
  `dispatch_cancel` with `waiting`, asks the app on the dispatch wire (`cancel_waiting`). The task
  leaves the question and never starts. No report comes from it, since it never ran.
- **Only the chat that asked for the task may.** A number that is another chat's reads the same
  as one that started or was cancelled, so a chat learns nothing of another chat's tasks by
  trying numbers. The numbers are one count for the project, so the gap between two of a chat's
  own says how many other tasks waited in between, and nothing more: no name, root or persona.
- **It is audited.** The cancel is recorded as `trust.sandbox.pass_on` under the root's run, with
  `asked: cancel`, the asking chat, the task's number and its name. The audit is written before
  the cancel is kept, as an answer's is: an audit the log refuses cancels nothing. If the task
  starts or is cancelled by the person while the audit is written, the cancel is refused and
  keeps nothing, and the line still records that the chat asked.
- **It never starts or lets go any task.** It takes one task off the question and does nothing
  else: the question's answer and its lapse stay as they were, and nothing is settled. A question
  nobody answered that holds no task after it is asked afresh by the next task, as after the
  person's Cancel. Nothing a chat does here answers the question, so no task runs without the
  sandbox without the person's one answer.
