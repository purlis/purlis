# Amended for #9756: the host holds a project's asks, 2026-12-17

The session host holds each project's open permission asks and takes their answers, so a client
other than the window can read one and answer it. This is the first part of
[ADR 0135](../0135-a-client-reads-a-snapshot-follows-changes-and-acts-once.md) to be built, in
[the session protocol](../0068-a-chat-lives-in-charterd-and-the-app-is-its-client.md)
(1.115), for the scopes that answer an ask today: `local-ui` and `approval`.

- **The window gives its own host a project's asks, as it shows them** (`hold_asks`). Only the
  window knows every value to mask, so only it says what an ask shows. The host writes the digest.
  It holds an ask for as long as the window that gave it is linked and lists it.
- **A runner chat's ask is the same.** Its hook's line passes through this machine's host unread,
  as before. The window that hears it gives the ask to this machine's host, never to the
  runner's. Nothing about asks is relayed, and what a runner's host says of them is not believed.
- **A client follows** (`follow_asks`): a snapshot at a revision, then each change, or the changes
  since its cursor. On a quiet stream the host sends its time once a minute.
- **An answer lands once.** `answer` carries the client's id for it, the store, the project, the
  digest and the time the client last heard the host. The host writes the id before it acts, keeps
  the outcome 7 days, and gives a retry the same one. An `answer` without them is refused, as every
  host did before.
- **The time an answer names is the host's**, as the host sent it, and one later than the host's
  time now is refused. The host's time is its wall clock's and never steps back: where the wall
  clock does, it goes on from the time given last, by a steady clock.
- **An outcome that did nothing is kept too**, so a retry is told the same. One is not: *answered
  elsewhere*, said while the first answer is still being carried out. That answer may yet fail,
  and the same answer sent again may then be the one that lands.
- **A field of `once` the host does not know is refused**, as ADR 0135 §4 says, though other
  unknown fields of a command are ignored. 1.115 is the first version with `once`, so no older
  client is refused by it.
- **The window carries the answer out** on the chat's own hook (`carry_answer`,
  `answer_carried`), so the harness hears it as it did. One the window does not say the end of in
  30 seconds is *not known*.
- **The window carries out only what it shows.** A carried answer names the digest of the ask it
  was taken on, and the window carries it out only where its ask still shows that. For an answer
  from any other client it also reads from its own ask that the choice is one such a client is
  offered.
- **The window gives the next host its open asks** where a host ends or its link is lost.
- **The window answers through the host too**, and the first answer wins for it as for any client.
  With a host before 1.115, one that holds none of the project's asks, or one that does not say
  in 5 seconds what the answer came to, it answers on the hook itself. The hook takes the first
  answer, so one handed over later does nothing.
- **What another client is offered:** a one-time allow of a command its one line shows whole, and a
  one-time deny. Every other choice is the window's, and so is every answer to an ask that elicits
  a secret.

## Two limits

- **Permission asks only.** An ask that is not a permission (a held dispatch, a blocked host, a
  merge) is the window's to show and to answer, as before.
- **Only while a window holds the project.** With none, the host holds no asks of it, and a
  permission is decided at the harness's own prompt, as before. A host that asks the person with
  its window closed is #2226 and #2244.

## Not here yet

These parts of ADR 0135 come with the client protocol:

- **The settle time.** An Allow that comes just after the ask was sent is taken.
- **A Deny that follows an ask to the one that replaced it.** A Deny on a digest that changed is
  told *changed*, with the ask as it is now, and is given again.
- **A device's own scope.**
