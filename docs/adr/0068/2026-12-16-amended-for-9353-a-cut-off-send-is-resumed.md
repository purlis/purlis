# Amended for #9353, a send of code that was cut off is resumed, 2026-12-16

This adds protocol rows to the record (session protocol 1.114), for the runner's half of resume
(#9337, phase P3, ticket E3a).

1. **A send says what it is.** `CodeHeld` gains `sha256`, the whole bundle's SHA-256, and `from`,
   where in the bundle this send's first byte is, on a resume. With `bytes` (1.103) and `send_id`,
   a send so named can be resumed.
2. **`send_id` is 128 bits.** The amendment of 2026-12-15 for #9352 reads, in item 3:

   > `CodeHeld` gains `send_id`, a number the client keeps for one send however often it sends it
   > again, so a second sender of that send is told it is running.

   It is now 128 bits drawn at random, written as 32 lowercase hex digits. A value up to 64 bits
   is still read and written as a number, the form of 1.110, so every recorded frame reads back.
   No window has sent the field yet. A host tells a link before 1.114 no id a number cannot hold.
3. **Two commands.** `code_resume {send_id}` answers `resume {bytes_held, sha256}`, the SHA-256 of
   the bytes held. It first ends any stream still bringing that send. An id not held answers none,
   never a refusal. While a send holds the repository it is `busy`. `code_drop {send_id}` lets go
   of what is held, ending a send still coming, and answers `done`. Both are `Power::Code`: a relay
   sends them on for its window alone, and a host answers them to another host's link alone, so
   nothing running on a runner asks its own host.
4. **`wrong_offset`.** A new refusal, with data `bytes_held`: a `take_code` whose `from` is not
   where the runner's partial ends. No code stream is opened for it. A link before 1.114 is told
   `not_started`.
5. **`heads_held` says `resumes`** among its abilities, where the host keeps partial sends. A
   window asks neither command, and names no `sha256` or `from`, to a runner that does not say it.

*Built as said.* A send that brings bytes that do not hash to its `sha256`, or more than its
`bytes`, is `came_short`, since no code of its own was decided for it: nothing is taken, nothing
is kept, and the window's next `code_resume` answers none.
