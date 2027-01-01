# Amendment 2027-01-01: a project may stop task chats opening issues

Amends [ADR 0125](../0125-blocks-are-off-by-default-and-opt-in-per-family.md). Projects that
dispatch many tasks collect more issues than they close, because a task files what it notices. An
instruction in a prompt does not hold by itself.

## Decision

**A new family, `guards.issues`, refuses a task chat's new issue** on the forge route. It takes
`off`, `log` and `enforce`.

- **No template turns it on, `strict` included.** It is not one of purlis's refusals from before
  Q308 but a project's own working rule, so only the key turns it on, and a policy spelled before
  the key existed (a start's, a chain's, an acceptance) reads as `off` for it, where every other
  family reads as `enforce`.
- **It asks who the chat is, by purlis's own record.** A task, and a handoff a task opened, are
  refused; a chat the person started, and a handoff of theirs, are not. A chat or an asker the
  records do not hold counts as a task.
- **It is a guard on the route, not on the forge.** Bots, CI and calls that do not pass the route
  are not stopped ([`docs/policy.md`](../../policy.md#a-task-chat-opens-no-issue)).

Everything else of the decision holds: loosening it waits for the press, a chain's floor and an
administrator's lock apply, and `log` writes one line and refuses nothing.
