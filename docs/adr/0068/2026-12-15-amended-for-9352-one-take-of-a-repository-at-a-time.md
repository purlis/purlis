# Amended for #9352, one take of a repository at a time, 2026-12-15

This adds protocol rows to the record (session protocol 1.110), for a runner's host that runs one
take at a time of each repository it keeps (#9337, phase P3, ticket E2, its runner half).

1. **One order per project and repository.** Until now a runner's host ran every transfer of code
   as it came: two sends of one repository wrote it at once, and `heads_held` could answer while a
   take was still moving the refs. Now takes of one repository run one after another. The order
   is held until the take ends, not until its link does. A take still waiting for its turn when
   its time runs out is `out_of_time`, and its sentence says another send was running. Another repository, `give_code` and the conversation commands are not held by it.
2. **`busy`.** A new refusal, with data `send_id` where the running send named itself. The
   record's refusal is *"a code a program reads, and a sentence a person reads"*
   (`session::Refusal`, ADR 0068 §4), with the optional `data` of the 2026-12-12 amendment for
   #9345; this adds the code and the field. Nothing was taken, and nothing of the refused send
   was asked for: no code stream is opened for it.
3. **A sender names its send.** `CodeHeld` gains `send_id`, a number the client keeps for one send
   however often it sends it again, so a second sender of that send is told it is running.
4. **A caller says that it waits.** `take_code` and `heads_held` gain `waits`. `busy` is said only
   to a command that carries `waits: true` over a link of 1.110 or later. Every other take
   queues for its turn, and every other `heads_held` is answered at once, as before: a window
   waits `answerWait` for it, far less than a large take, and on no answer sends the repository
   whole. A queued take's bytes are read as they come, as before, and only its take
   waits: a window gives up on a send whose code stream does not open. A relay before 1.110 drops
   `waits` as it passes a command on, so both the relay and the runner must be at 1.110 for
   `busy` to be said.
5. **What this narrows.** The 2026-12-12 amendment for #9345 said, in item 4, *"A host tells a
   link of a version before 1.109 `not_started` in place of each of the six codes"*. That stands
   for those six. A peer that cannot be told `busy` is not told `not_started` in its place: it
   queues, because a window reads `not_started` for a based send as a base the runner lacks and
   sends the repository whole. `Refusal::said_to` still says `not_started` for a `busy` passed on
   to a link before 1.110.

*D-9352-1, decided in implementation on D6.13 and design §4 of the code-to-runners effort. `waits`
and queuing for every other caller are decision D16 of that effort: the window of this version
does not yet wait on `busy` (#9352, the window half), and would have failed a second start sending
the same clone. D6.13 has the order cover `heads_held`; D16 narrows that, for a caller that does
not say it waits.*
