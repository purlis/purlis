# Amendment 2026-12-02: one live CI code, and scopes read back once none is live

Amends [ADR 0128](../0128-your-sign-in-brokered-one-approach-for-every-forge.md), D1.1 and D8.3.
From #8664.

## What was wrong

The person pressed **Allow CI files** on a held CI-file push and allowed the code on GitHub.
Purlis kept the second token (the keychain item `workflow` was written at 11:57:51Z), but chats
lost GitHub, and the push stayed in Asks.

The accounts file showed why. The GitHub account had **no `scopes`**, and `ci_flows` still held
a code issued about 11:47 that nobody allowed. **Two codes had been issued.** `workflow::keep`
retires only the code it was given, so the earlier one was still live, and `keep` answered
`Outcome::KeptAccountHeld`: the second token was kept, but the everyday token's scopes stayed
unknown, because the live code could still fold `workflow` in unseen. A sign-in with unknown
scopes is served to no chat. **The record held no way back but a new sign-in**, so chats stayed
cut off after the earlier code lapsed at 12:03.

The second code came from the window. `forge_ci_permission_start` asked GitHub for a new code on
every call, and the dialog calls it in an effect, so any remount issued another: React's
StrictMode mounting twice, the dialog closed and opened again, Try again, or a press in both Asks
and Settings. A cancel dropped the app's hold on the code, but GitHub kept it approvable for its
quarter hour.

Nothing of this was in the app log: the second sign-in logged no outcome at all.

## What changes

1. **One live code per account.** A press while the account's code still has more than two
   minutes left shows that code again and asks GitHub for none. A cancel stops only the waiting
   and keeps the code for the next press. Presses are serialised, so two at once make one code.
   The code is let go when GitHub grants it, refuses it or lets it lapse.
2. **Scopes are read back once no code is live.** When an account's scopes are unknown (a browser
   sign-in on GitHub), the renewal thread looks at it every minute. As long as a code can still be
   approved, it does nothing. Once every code has lapsed or ended, it reads the everyday token
   back at the forge and records what the forge says, as `keep` would have. Without `workflow`,
   chats are served again. With `workflow`, the account is recorded as folded and served to no
   chat (the Notice says to sign in through a narrower grant). If the forge says nothing of
   scopes, they stay unknown. **The person never signs in again to get their chats back.**
3. **No read-back while a code is being asked for.** `workflow::begin` records a `starting`
   entry in `ci_flows` before the forge is asked. `pending` replaces it with the code. Without a
   code it lapses after two minutes (the forge was not reached, or the app quit). So a read-back
   cannot record clean scopes between the press and the code.
4. **Every outcome is logged,** with the account id and the code a person types (no secret): a
   code issued or shown again, granted, refused, lapsed, cancelled or a poll that failed, and then
   kept, kept with the account held, folded, or not kept and why. A read-back logs what it
   recorded.
5. The dialog tells every list of accounts in the window to read again when its wait ends, so
   Settings shows "CI files allowed" without being reopened.

## Why this is safe

The everyday token's scopes are unknown only because a live code might widen its grant. Once no
code can be approved, nothing can change the grant unseen, and the forge's own answer is what a
fresh sign-in would record. The read-back fails closed: no answer, or an answer without scopes,
records nothing, and an answer with `workflow` records it.
