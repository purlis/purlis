# Amendment 2026-12-05: a search reads a quoted title's letters beyond ASCII

Amends [ADR 0128](../0128-your-sign-in-brokered-one-approach-for-every-forge.md), D3e (the GraphQL
tables), and the amendment of 2026-12-02, "the route carries read-only requests scoped to a
chat's repo", on how an issue search's query is read. Field report #8084.

## What was wrong

`gh issue list --milestone "M66 · UI system"` on the chat's own repo was refused as
`GraphqlOtherRepo`. gh sends it as an issue search whose query names the milestone by its quoted
title (`milestone:"M66 · UI system" repo:acme/app state:open type:issue`). The reading of a search
query (`graphql::search_repos`, which REST's `GET /search/issues` shares) took only printable
ASCII and the space, so any title with a `·`, a dash or a letter beyond Latin refused the whole
search.

## The decision

- **Inside a double-quoted value, a search query may hold a letter or digit of any script, and
  the middle dot (`·`), the en dash (`–`) and the em dash (`—`)** (`graphql::quoted_letter`).
- Outside a quote, the reading is unchanged: printable ASCII and the space only.
- Everywhere, a space of any other width, a format character (a zero-width space), a quote of any
  other form (`“`, `»`) and a spacing modifier letter that looks like one (`ʺ`, `ˮ`) are still
  refused. Each of them could end a quote or a term at a place this reading does not, and so
  hide a qualifier that says which repos are searched.

## Not decided here

#8078's other two reads stay off and wait for a ruling. REST's `issues/{n}/timeline` carries
cross-referenced issues of other repos (the amendment of 2026-12-02); the merge-queue events are
read through GraphQL's `timelineItems`. `GET actions/variables/{name}` is the repo's
administration, as the census records.
