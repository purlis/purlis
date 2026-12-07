# Amendment 2026-12-07: a refused second sign-in keeps its ask

Amends [ADR 0128](../0128-your-sign-in-brokered-one-approach-for-every-forge.md), D8.3, and the
amendment of 2026-12-01, "the second token is renewed as the first is". From #8852.

## What was wrong

GitHub answered 401 to the second token about three hours after the person allowed CI files, well
inside the token's eight hours, on a build that already renewed it. The approved ask ended, and
the chat's next push was answered with that ending.

Ending the ask dates from #7658, when a press on the same ask could only send the same dead token
again. Since #8265 an ask whose second sign-in is missing waits, offers **Allow CI files** and
holds its push back until the sign-in is made, so ending it no longer protects anything.

**Why GitHub refused the token is not known.** The app log did not say which way the token was
dropped.

## Decision

1. **A 401 to the second token leaves the ask waiting.** The press says GitHub refused the
   sign-in and that nothing was pushed, and the chat is told nothing, since nothing ended. The
   renewal and the one resend of 2026-12-01 are unchanged and come first.
2. **Nothing is pushed without the person.** A later press reads the repo and the clone again, as
   every press does, and where purlis removed the token the ask offers **Allow CI files** and
   holds its push back until the new sign-in is made. A token that could not be renewed because
   the forge was not reached is kept, and the next press tries it again.
3. **The app log says why a second token was removed**: nothing to renew it with, a renewal the
   forge refused, or a 401 to the push sent once more. It names the account and never a token.
