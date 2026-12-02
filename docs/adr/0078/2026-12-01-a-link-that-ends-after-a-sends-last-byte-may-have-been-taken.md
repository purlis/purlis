# Amended 2026-12-01: a link that ends after a send's last byte is a send the runner may have taken

Amends the same day's amendment on a Cancel after a send has all gone (#8527). Issue #8550.

1. **A send whose link ends once every byte of it has gone is said as one the runner may have
   taken**, never as one that did not reach it: "…, after all of its code had gone to the runner,
   which may have taken it", and in the start's words "the code of X went to the runner whole: …".
   From its last byte the runner has the whole send and reads its end, the shut or the stream let
   go of, at the length it was told (1.103), so it can take it however the link ends after that.
   Its `code_send` line reads `gave_up` with the cause `ended`: the end state of a wait that ran
   out on work that may still finish (#4264, #7236), and the cause that says why (#8495).
2. **It holds with or without a Cancel.** A Cancel after the last byte waits for the runner's
   answer (#8527); a link that ends within that wait is no answer that the runner did not take
   it, so it is said the same way.
3. **"All gone" is the same mark #8527 set**, at the last byte, before the shut. A link that ends
   before then still says the send did not reach the runner, its line `refused` with the cause
   `ended` (#8495): the runner takes nothing of a send that came short.
4. **Only a link that ended counts.** A refusal by the runner, a stall or a send out of its time
   says what it did before: the runner answered, or this window's own bound decided it. What the
   runner holds after a send it may have taken is not known here, so the next send asks it
   (`heads_held`, 1.100), as after any send that failed.
