# Amended 2026-12-02: a send the runner may have taken says so once, and a move made again lands

Amends the two amendments on a send whose every byte has gone: the Cancel's of 2026-12-01
(#8527) and the link's end of 2026-12-02 (#8550). Issue #8679.

1. **What a send the runner may have taken says is worded in one place**
   (`NotSent::said_of`): "{what} went to the runner whole, which may have taken it: {why}", where
   {what} is the code of a repository, the work in a clone or a chat's conversation. Before, the
   words of the send's end said it again ("…, after all of it had gone to the runner, which may
   have taken it", and the Cancel's "…after all of its code had gone to the runner, which did not
   answer in time and may have taken it"), so the person read it twice in one sentence
   (docs/ui-copy.md). The send's end now says only why: the link's own words, or "the person
   cancelled this start, and the runner did not answer in time", with the pool's answer wait it
   ran out of. Whether it may have been taken is the send's `reached`, and only `said_of` words
   it. A send that came short still says it did not reach the runner, or did not move.
2. **A move made again after the runner took the first lands**, as the move it was. The runner
   keeps what it took as what both ends agreed (`refs/purlis/moved/<branch>`), and this machine
   records nothing until the runner answers, so the move made again is taken over onto the
   runner's work tree as the first left it, whether the work here changed since or not. No chat
   runs there in between: the move stopped, and the chat stayed here. A conversation the runner
   kept is replaced whole by the one carried again (`conversationmove::keep`).
