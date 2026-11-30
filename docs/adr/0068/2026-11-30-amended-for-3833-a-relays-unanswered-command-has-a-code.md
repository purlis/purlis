# Amended for #3833, a relay's unanswered command has a code of its own, 2026-11-30

This adds to the 2026-10-20 amendment for #2679, which has a host relay a window's link to a
runner.

1. **`not_answered` (session protocol 1.101).** A command a relaying host handed to its link to
   the other host, and had no answer to, is refused `not_answered`: the link ended before the
   answer came, or what came was no answer to it. The command may have reached the other host
   and been carried out there (a link that ends may also have written none of it, which the
   relay cannot tell apart). So is a start that ran past its limit (three minutes, #7187) once it
   was handed to a link, however the link stands when the limit ends: the relay marks the start
   as it hands it on, and reads the mark, not the link's standing. One that ran out before it was
   handed to any link was sent nowhere and stays `not_started`. Before 1.101 the relay said
   `not_started` for all of these, which a window reads as a start that did not begin. Any
   relayed command may be refused `not_answered`, not only a start; nothing reads `not_started`
   of the others. The other host's own refusal is still passed on as it said it. *D-3833-1,
   decided in implementation.*
2. **A command on a client link that has already ended keeps `not_started`.** The relay refuses
   it before sending it anywhere, so nothing of it ran on the other host: that is what
   `not_started` means. *D-3833-2, decided in implementation.*
3. **The window counts `not_answered` as a start that may have run.** It is not among the codes
   that say nothing started (#3702), so the start stays asked to run (#4781) and a chat that runs
   without the sandbox leaves its runner untrusted (D-2050-27). The start's step ends `gave_up`,
   not `refused`, as a wait that ran out does (#7236). *D-3833-3, decided in implementation.*
4. **Minor 1.101, no gate.** A window before 1.101 reads `not_answered` as any code it does not
   know: a refusal whose `why` it shows, and, from 1.49, when #3702 took only named codes at
   their word, a start that may have run. A relay before 1.101 still says `not_started`, which a window takes at
   its word, as before. *D-3833-4, the minor given by the protocol owner on 2026-11-30.*
