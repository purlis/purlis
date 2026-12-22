# Amended 2026-12-18: a chat without the sandbox passes it on to its own tasks by one answer

*For #7612, part 2. Amends section 7's "never inherited by a new chat", and the amendment of
2026-12-17, whose last line said a task always keeps its sandbox.*

Section 7 gives a person's opt-out to one start of one chat, and says a new chat never inherits
it. A chat the person ran without the sandbox to do work that needs it then dispatched tasks to
its own persona, and every one of them was sandboxed. The work it handed on was blocked where its
own was not.

- **Only the person's answer passes it on.** The first time such a chat dispatches a task to its
  own persona, the task waits, and the person is asked once, on the chat's pane and in Asks,
  whether its tasks of that persona run without the sandbox too. One question names every task
  waiting on it. A task that joins redraws it, and a press is ignored for a short settle time
  after any redraw. Run asks a second time before it answers. Keep is one press. Both answers are
  audited (`trust.sandbox.pass_on`) before anything changes. No chat, command line or file
  answers.
- **Only a root asks.** A root is a chat the person started or restarted without the sandbox
  themselves. A task that started without it by a root's answer is never a root, and it follows
  its root's answer for its own tasks. The persona is the one the root started as, held from its
  start. A project default that changes later never changes which persona is passed it.
- **The chain is unbroken or nothing passes.** A task as another persona, a task from a chat that
  runs sandboxed, a handoff and the person's own dispatch are each sandboxed, and nothing below
  them is passed anything. This holds even where the chain would carry on as the same persona
  further down.
- **It lives in memory, with the root's run.** A restart, hibernation or close of the root ends
  its answer. So does the end of its program, whatever ended it, since that ends the run the
  answer was for. A restart of the app ends it too. Tasks already running keep what they started
  with. The root's tab says which way its answer went, and its Restart menu changes it.
- **Never on a pool, and never against policy.** A task on a pool is never asked and always
  starts sandboxed, since its runner sandboxes every chat. Under a policy that locks the sandbox,
  forbids the opt-out or uses the strict template, nothing is asked. Policy is read again at each
  dispatch, so a policy that tightens later wins over an answer already given.
- **Unanswered, it does not hold the work for ever.** After ten minutes the waiting tasks start
  sandboxed, even where an answer arrives while they are starting. The question stays in Asks,
  and a later answer applies only to tasks asked for after it. One question holds at most 16
  waiting tasks. A task asked for again joins once, and a task past the 16th starts sandboxed.
- **An answer is to the tasks that were shown.** While tasks wait, only the question's own
  notice answers, because it lists them. The Restart menu's row changes the answer only while no
  task waits.
  While a task is held, `purlis dispatch` tells the chat that the task is held for the person.

A task passed the start is recorded as any opt-out is (`trust.sandbox.off`), with a reason that
names the chat it came from.
