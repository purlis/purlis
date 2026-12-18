# Amended 2026-12-18: All chats says how long asks waited

Amends [ADR 0121](../0121-attention-what-waits-on-you-reaches-you-and-nothing-else-interrupts.md)'s
decision 18, for the phone inbox ([docs/phone-inbox.md](../../phone-inbox.md), #9766).

**Each project's line for the week also says how long its asks waited for the person in all**: the
sum of the times from each answered ask being raised to its answer, over the asks of the last seven
days whose raising is known, beside the median time to answer. An ask whose raising its source did
not know adds no wait, and none is guessed for it.

**Counted on this machine and sent nowhere.** It is read from the answers this machine keeps
already (`<data>/inbox/rules.json`), and nothing new is kept for it. No telemetry carries it.

**An answer given from a phone counts too.** The window carries out an answer another client gave
through the session host, and notes it there as Asks notes its own, so the week counts every
answer, wherever it was given.

**Why the sum.** The median says how quickly the person usually answers; the sum says how much time
chats spent held on them, which is what answering away from the computer is meant to shorten.
