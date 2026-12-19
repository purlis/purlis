# Amendment 2026-12-19: the socket door carries only GitHub's places, and punctuation hides no scope

Amends [ADR 0128](../0128-your-sign-in-brokered-one-approach-for-every-forge.md), D3c (the chat's
unix socket) and the amendment of 2026-12-16, "a search reads a quoted value that holds a colon".
Follow-ups of #7686's review, #7689 items 2 to 4.

## What was wrong

- **The plain HTTP door forwarded a host that is not GitHub's.** The door on the chat's unix socket
  is `gh`'s, and a `Host` without a port was read as 443 only for a GitHub API host. But a `Host`
  with its port said out loud, such as `gitlab.com:443`, was carried to that forge. It was not a
  leak: the TLS door applies the same policy to that host. It was a second way in that nothing
  needs.
- **Only `(`, `-`, `+` and `!` were left out before a search qualifier was read.** `#org:acme` or
  `,org:acme` beside a valid `repo:` was forwarded. It would only widen the search if the forge
  dropped that punctuation, which is not known either way.

## The decision

- **The socket door carries a request only to a place one of the chat's GitHub repos is served
  at**, by git or by the API, at its own port, in any case of the host (`ChatPolicy::is_github_place`).
  Any other host, with a port or without, is refused there with `HostNotAllowed`.
  `github.localhost` still maps to the chat's one GitHub host, and a `Host` that cannot be read
  is still refused as malformed.
- **A search qualifier is read after any leading ASCII punctuation.** A term that names which
  repos (`repo:`, `org:`, `user:`, `owner:`, `team:`, `enterprise:`, in any case) after any
  punctuation is refused, as the words of the refusal already read it (`graphql::search_refusal`).
  Only a lower-case `repo:` at the term's start still scopes a search.
