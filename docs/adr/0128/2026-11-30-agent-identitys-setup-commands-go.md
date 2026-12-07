# Amendment 2026-11-30: Agent identity's setup commands go

Amends [ADR 0128](../0128-your-sign-in-brokered-one-approach-for-every-forge.md) as amended
[2026-11-29](2026-11-29-pool-setups-identity-step-is-forge-sign-in.md), whose *Not changed* kept
"the core's refused setup functions and their commands". The steward's call on #8313, for the
person's review.

## What was wrong

Since #8276 nothing in the window called Agent identity's setup commands, and two of them,
`agent_identity_finish` and `agent_identity_stand`, still read an App's key from the vault to reach
GitHub. A command nobody calls is still one the window can invoke.

## The decision

- **The window's commands are `agent_identities` and `agent_identity_remove`, and no other.**
  `agent_identity_create`, `_create_cancel`, `_reopen`, `_create_from_address`, `_stand`, `_lines`
  and `_finish` are unregistered and deleted, with their bindings. What the tab reads loses the
  fields only setup drew: the owners and personas offered, and an App's standing on GitHub.
- **Removal still asks GitHub for the App's page**, as H built it: `agent_identity_remove` signs the
  App's JWT with its kept key, once, before the key goes, and reads who the App is and where it is
  installed. It mints no installation token, so no command the window can call reads an App's key
  to get a token that acts on a repo.
- **That narrows #8313's second criterion**, which reads "Nothing the window can call reads an App's
  key to get a token". The App's JWT is a token GitHub takes, and removal still signs one, because
  the App's page needs its slug and owner and only GitHub knows them. The person's review decides
  whether that narrowing stands: dropping the page from a removal's Notice would meet the
  criterion as written. Reading only `GET /app` for the page, not where the App is installed too,
  would be a smaller ask of GitHub, and is left to the core's own change.
- **The core keeps its refused setup functions** until the switch goes, as H said: the dead mint
  code is the switch's to delete, not this change's.
