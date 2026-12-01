# Amendment 2026-11-29: a CI-file push without its second sign-in is asked

Amends [ADR 0128](../0128-your-sign-in-brokered-one-approach-for-every-forge.md), D1.1 and D8.3,
and the amendment of 2026-11-23, "a refused push says why". From #8265 (with #8266 folded in).

## What was wrong

After a purlis restart, CI-file pushes from three task chats were refused outright: "A push that
changes CI files is not offered: pushing a CI file needs a second sign-in". No Ask or Notice
reached the person. git cut the reason short in its `[remote rejected]` line, and the Asks raised
just before the restart vanished without a word to their chats.

Three things made it so:

1. **The CI-file act was offered only where the second sign-in could be had at the ask.** A push
   asked before the person had allowed CI files, or while the second token could not be read, was
   refused with nobody asked, though `docs/forges.md` said the window offers **Allow CI files**
   the first time one is asked for.
2. **A keychain read that failed was read as a sign-in never made.**
   `accounts::workflow::availability` answered `NeedsPress` whenever the store could not say the
   item was there. Each process asks the keychain about an item once and answers from memory
   after (#2656), so before a restart the second token was read from memory, and the first read
   after one reached the keychain itself. A read that failed then (the keychain locked, or a
   read that would have asked the person) was told as "needs a second sign-in". The item was in
   the keychain: on 2026-11-29 it was there, under the account's service, field `workflow`.
   Which read failed in the reported runs cannot be told from the app's log, which records no
   keychain read. The fix covers every failing read, not one guessed cause.
3. **The reason was cut at 200 bytes**, purlis's own cap on a report-status line (`gitsay`), and
   **held acts live in memory only**, so a restart dropped the asks with no word to their chats.

## Decision

1. **A CI-file push is asked whether or not the second sign-in is there.** The CI-file check, the
   diff and the two presses are unchanged. `WorkflowCredential::offered` alone decides whether
   the act is refused at the ask, and only where no sign-in could make it (GitHub folded
   `workflow` into the everyday sign-in: push it from your own terminal). The press reads the
   credential (`WorkflowCredential::secret`) as before: **without it nothing is pushed**, the
   press says why, and the ask waits again. No push is made without the person's two presses and
   the `workflow`-scoped second token.
2. **The window says when an ask waits on the second sign-in, and offers it.** Each listing of a
   project's held acts reads, for a CI-file push on GitHub, whether the second sign-in of the
   repo's chosen account can be had now (`HeldActShown::ci_sign_in`). It is read live and is
   never part of the digest a press names. The row then says why, offers **Allow CI files** for
   that account, and holds its push back until the sign-in is made.
3. **A keychain that cannot be read is `Availability::Unreadable`, never `NeedsPress`**, in the
   store's own words. It is said as such, and no credential is handed out of it.
4. **A reason the report-status line cuts is also said whole.** Where the client asked for a
   side-band, the whole reason (one line, at most 4000 bytes) goes first on its progress channel,
   which git prints as `remote: …`, and the `ng` line keeps the short one.
5. **A restart tells each chat whose held act waited that it was lost.** The project keeps
   `.charter/held-acts-waiting.json` (Clone state, `docs/plane-format.md`): which asks wait, for
   which chat by its lasting id, and what they name. It holds no fact a press reads and no secret,
   and it is written only once the launch has told the last run's. At the next launch, once the
   chats are put back, each chat named there that is open again is told, as an Ask's answer
   (`Answer::LostInRestart`), that its ask was lost and that asking again asks the person again.
   Nothing is asked again or pushed from the record. The asks themselves still live in memory
   only: persisting them would mean trusting a press to facts read before the restart, and the
   chat's next try reads everything again.

## Consequences

- A chat that pushes a CI-file change before the person has allowed CI files is told the person
  was asked, and its push is made only once the person allows CI files and presses.
- `#8254` tells a chat every way a held ask ends within one run. This is the one way it ends
  across runs, on the same road and in the same words' module (`askoutcome`).
