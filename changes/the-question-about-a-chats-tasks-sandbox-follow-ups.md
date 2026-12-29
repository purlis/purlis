### Security

- **The question about a chat's tasks' sandbox asks again after a policy is lifted.** A policy
  that keeps every task sandboxed now forgets the answer you gave before it, so lifting the policy
  asks again instead of bringing back an old Run. An answer is recorded only once it is accepted,
  and a chat whose restart fails after its program ended loses its answer, as any ended chat does
  (#9842).

### Changed

- **Each task waiting on the question about a chat's tasks' sandbox shows the start of its
  brief**, so two tasks of the same name can be told apart, and a task that joins under a name
  already listed is marked new. A waiting task is also listed in its asking chat's
  `purlis dispatch list`, with no chat number yet (#9842).
- **You can cancel one task waiting on the question about a chat's tasks' sandbox.** Each task
  in the question's list, on the chat's pane and in Asks, has its own **Cancel task**. That task
  never starts, the chat that asked for it is told, and the question's other tasks still wait
  for your answer. A waiting task's `wait` or `cancel` under chat 0 is refused with "no chat
  yet" (#9842).
