# Amendment 2026-12-16: a search reads a quoted value that holds a colon

Amends [ADR 0128](../0128-your-sign-in-brokered-one-approach-for-every-forge.md), D3e (the GraphQL
tables), and the amendment of 2026-12-02, "the route carries read-only requests scoped to a
chat's repo", on how an issue search's query is read. Field reports #7689 and #9393.

## What was wrong

A quoted value holding any `:` was refused, so `gh pr list --label "type: bug"`, which sends
`label:"type: bug"`, was refused, and so was a milestone named `v1: beta`. The refusal was
`GraphqlOtherRepo`, though no other repo was involved. A search joined with `OR` was refused under
the same name.

## The decision

- **A quoted value may hold a `:` only under `label:` and `milestone:`**, with or without a
  leading `-`. Such a value must be ASCII (a letter beyond it may fold to a letter of a
  qualifier), and may hold neither one of the qualifiers that say which repos a search is of
  (`repo:`, `org:`, `user:`, `owner:`, `team:`, `enterprise:`, in any case, anywhere in it) nor a
  word that is `OR`, `AND`, `NOT`, or only `|` and `&`.
- This relies on the forge reading a quoted value as one value. gh sends a label that way, and
  GitHub documents it ("Understanding the search syntax", "Use quotation marks for queries with
  whitespace"). It was not tried against the forge with a colon, which is why the value is
  bounded as above.
- A quoted phrase with no qualifier name that holds a `:` is refused, as before.
- **A search of the chat's own repo that is refused names its cause**
  (`Refusal::SearchNotCarried`): a boolean operator, a quoted value that holds one of those
  qualifiers, or a colon in a quoted value that is not read. A query this reading cannot take at
  all names none of these. A search that names another repo or owner, or none of the chat's, is still refused
  as another repo's. The cause only chooses the words: nothing of a refused search is forwarded.

The reading is the same for GraphQL's `search` and for REST's `GET /search/issues` and
`GET /search/commits` (`graphql::search_repos`).
