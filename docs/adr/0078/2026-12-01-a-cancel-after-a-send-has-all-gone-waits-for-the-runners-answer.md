# Amended 2026-12-01: a Cancel after a send has all gone waits for the runner's answer

Amends the two amendments of the same day on a send of code, after #8496 and #8512 gave a start's
send the person's Cancel. Issue #8527.

1. **A send whose every byte has gone is not stopped by a Cancel.** From its last byte the runner
   has the whole send, and takes it whatever the window does: the shut has it read the end, and a
   stream let go of is read as an end too, at the length it was told (1.103). So a Cancel seen
   after the last byte waits for the runner's answer, at most the pool's answer wait (30 seconds
   by default; on a link to no pool, the window's own `ANSWER_WITHIN`), and keeps it: the code taken is said as taken, its
   `code_send` line `done`, and the start stops at its next step, as any Cancel stops it. A
   refusal is kept as a refusal.
2. **With no answer within that wait, it is said as a send the runner may have taken**, never as
   one that did not happen: "after all of its code had gone to the runner, which did not answer in
   time and may have taken it", with the pool's answer wait it ran out of in its words and kept
   for the attempt, as every answer wait that runs out is; its `code_send` line `gave_up`, the end state of a wait that ran out on work that may still
   finish, as a start the window stopped waiting for is said (#4264, #7236). What the runner holds
   is then not known here, so the next send asks it (`heads_held`, 1.100), as after any send that
   failed.
3. **Chosen over waiting out the send's own bound.** That bound is the pool's longest code send and
   its grace, minutes, and the person has asked to stop: a dialog that stays for minutes after
   Cancel reads as one that did not hear it. The answer wait is the window's bound on any one
   answer, and a runner that has the whole send answers within it unless its git is slow, when
   "may have taken it" is the truth. A Cancel before the last byte still ends the send at once, and
   the runner takes nothing of what came short (#8496).
4. **A last byte that goes as the Cancel is seen counts as gone.** Where the transfer is stopped
   mid-way through writing its last byte, every byte may have gone by the time it stops, and a
   stream let go of then ends at its full length, so that Cancel is said as after the code had all
   gone too, re-read once the transfer has stopped.
5. **A send's outer bound grows by one answer wait**: the transfer is waited for until the send's
   time, the grace after it and one more answer wait, so a Cancel's wait after the last byte never
   cuts into the grace. The window's lock on the runner's project is held through that wait, so a
   start made again at once may wait up to it.
6. **It holds for every send through the same transfer**: a start's send, a move's work tree and a
   moving chat's conversation. A fetch has no last byte of the window's, so a Cancel ends it at
   once, as before.
