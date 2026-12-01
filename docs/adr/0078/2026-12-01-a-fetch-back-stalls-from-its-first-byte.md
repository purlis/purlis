# Amended 2026-12-01: a fetch back stalls from its first byte

Amends the amendment of the same day, `2026-12-01-a-send-of-code-ends-only-when-it-stalls.md`,
whose third point gave a fetch back no stall bound. Issue #8497.

1. **A fetch back's stall clock starts at its first byte.** The runner opens the stream and then
   runs `git bundle`, so the wait for the first byte is bounded only by the fetch's whole time
   (`TRANSFER_WITHIN`, 10 minutes), as before. Once a byte has come, a fetch where nothing more
   comes for 30 seconds (`STALLS_AFTER`) ends, said as stalled, with how much had come
   (`code::copy_fetched`). The runner is not asked to say when its bundle is ready: that is a frame
   the session protocol does not have, and the first byte says the same.
2. **A fetch's stream has 30 seconds to open.** Every host since 1.34 opens the code stream as the
   first thing it does for a transfer, before any git (`move_code`), and a transfer waits in no
   call lane (`Lane::of`), so a stream not open within the stall bound is a link gone quiet, never
   a large repository.
3. **A fetch is said as a fetch.** Its stall reads "the fetch from the runner stalled", never "the
   code send" (`code::Direction`): a fetch brings back code, a moving chat's work or its
   conversation.
4. **A start's send says its progress in whole MiB, and nothing under 2 MiB** (#8498), as #3070
   left it. A send that small is gone in about a second over every link measured, so a finer unit
   would flash and vanish; one that stops moving is ended within 30 seconds and said stalled with
   the KiB it got to.
5. **A send whose every byte went is never said stalled** (#8501). Its stream's shut is no longer
   held to the stall bound: the host reads a send to its end (`take_in`), and the length it was
   told only refuses one that comes short, so a shut given up on never has the host take the
   send. In Yamux 0.14.1 a shut waits only while the link's command queue is full, and once
   given up nothing queues the end again. The shut is waited for within the send's whole time and
   the grace after it, as the runner's take after the last byte is (the same day's amendment,
   #3070); a send that runs out of that time says its pool's limit, as any send past its time
   does.
