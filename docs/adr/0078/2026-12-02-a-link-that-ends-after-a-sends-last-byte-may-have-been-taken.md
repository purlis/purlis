# Amended 2026-12-02: a link that ends after a send's last byte is a send the runner may have taken

Amends the amendment of 2026-12-01 on a Cancel after a send has all gone (#8527). Issue #8550.

1. **A send whose link ends once every byte of it has gone is said as one the runner may have
   taken**, never as one that did not reach it: "…, after all of it had gone to the runner, which
   may have taken it". From its last byte the runner has the whole send and reads its end, the
   shut or the stream let go of, at the length it was told (1.103), so it can take it however
   the link ends after that. A start's send says "the code of X went to the runner whole: …", and
   its `code_send` line reads `gave_up` with the cause `ended`: the end state of a wait that ran
   out on work that may still finish (#4264, #7236), and the cause that says why (#8495).
2. **It holds for every send of the same kind**: a start's send, a send ahead of a move, a move's
   work tree and a moving chat's conversation. Each says, in its own words, that it went to the
   runner whole, never that it did not reach it or did not move. The move still stops there: what
   the runner holds after it is not known here, so the next send asks it (`heads_held`, 1.100),
   as after any send that failed.
3. **It holds with or without a Cancel**, and whichever ends first, the runner's answer or the
   shut after the last byte. A Cancel after the last byte waits for the runner's answer (#8527);
   a link that ends within that wait is no answer that the runner did not take it.
4. **"All gone" is the same mark #8527 set**, at the last byte, before the shut. A link that ends
   before then still says the send did not reach the runner, its line `refused` with the cause
   `ended` (#8495): the runner takes nothing of a send that came short.
5. **Only a link that ends within the send's time counts.** A refusal by the runner or a stall
   says what it did before. **A send out of its time is left out on purpose**, even where its
   link ends in the grace after its last byte: this window's own clock decided it first, and the
   limit it hit is what the person can act on, said and kept for the attempt (#4275). The link's
   end is said beside that limit, as anything the host says by the end of the grace is.
