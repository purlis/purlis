# Amendment 2026-12-01: the second token is renewed as the first is

Amends [ADR 0128](../0128-your-sign-in-brokered-one-approach-for-every-forge.md), D1.1 and D8.3,
and records one answer of Open item 3. From #8543.

## What was wrong

The person pressed **Allow CI files** three or four times in a few days, and each time a later
CI-file push asked for it again.

The record expected GitHub's tokens on an OAuth app not to expire (the lifetime table: "does not
expire", no refresh token), but it also said: "The sign-in still reads `expires_in` and
`refresh_token` from GitHub's reply and refreshes if they are present … no path assumes it."
**The live reply carries both.** On the reporting machine the app log records "renewed its
sign-in to github.com before it ended" about every 7 h 45 min (15 renewals, 2026-11-26 to
2026-12-01): an eight-hour token, renewed 15 minutes ahead (`credential::renewal::LEAD`).

The everyday sign-in kept the pair and renewed it. **The second sign-in did not:**
`workflow::keep` kept `granted.access` alone and dropped the refresh token and the expiry. Eight
hours after the press the second token was dead. The next approved CI-file push got a 401,
`workflow::refused` deleted the item, and the ask said to allow CI files again: the daily loop.

The two other causes #8543 named are not what happened here:

- **Scope folding** (Open item 3): the account's recorded scopes are `read:org` and `repo`, with
  no `workflow`. A fold would have recorded `workflow` and stopped serving the everyday token,
  and chats were served throughout.
- **Lost with the account**: the second token is kept under the account's id
  (`purlis/@forge/<host>/<id>`, field `workflow`), which a sign-in reuses. The clone-key change
  (#8442, #8526) moves `push-remotes.json` and `forge-repos.json` only. The log shows no
  sign-out, and a renewal refused by the forge (which deletes both items) would have signed the
  everyday account out too, which it never was.

## What changes

1. **The second token is kept as the everyday one is**: the pair (`access`, `refresh`,
   `expires_at`) the reply gave, in its own item. An item written before this, the token as text,
   is still read.
2. **`workflow::for_ci_push` renews it first** when it has less than five minutes left
   (`refresh::AHEAD`), with the same refresh call, the same locks and the client id the account
   signed in through. The renewed pair is kept before it is used.
3. **A renewal the forge refuses ends it and says why** (`CiPushCredential::Ended`): the item is
   deleted, the window is told as for a 401 (`Trouble::SecondSignInRefused`), and the ask says
   GitHub ended the permission and to allow CI files again. **A forge that cannot be reached ends
   nothing:** the token serves while it lasts, and a push after that waits and says why.

4. **A 401 to the second token never deletes a pair that could still serve** (#8576). The item
   is read afresh, past this process's memory. If it no longer holds the refused token (another
   process renewed it), the push is sent once more with the token it holds, and nothing is
   deleted. If it still holds it and has a refresh token, it is renewed once now, whatever its
   expiry says, and the push is sent once more. Only a token with nothing to renew it, a renewal
   the forge refuses, or a 401 to the push sent once more deletes it.
5. **A renewal reads the pair afresh under its locks** (#8576), as the everyday sign-in's does, so
   a refresh token another process spent is never sent again.
6. **An item that starts with `{` is the pair or nothing** (#8576): one that does not parse, or
   whose access token is empty, is an error and is never sent as a token. Only text without the
   `{` is the bare token of an item written before the pair.

The rest of the record holds. The second token is still read only by the app's held push and
never on a chat's route. The refresh token is a secret of the same item, kept out of the log as
the everyday one's is.
