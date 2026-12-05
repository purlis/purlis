# Amendment 2026-12-05: a search of a chat's repo may group its words

Amends [ADR 0128](../0128-your-sign-in-brokered-one-approach-for-every-forge.md), D3d (the REST
allowlist) and D3e (the GraphQL tables), and the amendment of 2026-12-02, "the route carries
read-only requests scoped to a chat's repo". Field reports #8081 and #8399.

## What was wrong

- gh 2.106 sends `gh issue list --search is:open` as
  `search(type: ISSUE, query: "( is:open ) repo:owner/name state:open type:issue")`: the
  person's words in a group of their own. The route refused every search with a parenthesis, so
  a chat could not search its own repo's issues with gh's own command.
- An issue list filtered by issue type (`GET /repos/{owner}/{repo}/issues?type=Bug`) was refused
  as a request the route does not carry: `type` was not one of the read keys.

## The decision

- **A search may hold a group when each parenthesis is a term of its own** (`(` and `)` with a
  space on each side), the groups are balanced, and the `repo:` that scopes the search stands
  outside every group. Without a boolean operator a group only narrows, and `OR`, `AND` and
  `NOT` stay refused wherever they are. A forge that reads such a parenthesis as text and not as
  a group reads the same `repo:` outside it, so the search is scoped either way.
- A parenthesis joined to a word (`(repo:a/b)`, `-(`, `is:open)`), a parenthesis inside a quote,
  a group left open or closed twice, and a `repo:` inside a group stay refused. The reading is the
  same for GraphQL's `search` and for REST's `GET /search/issues` and `GET /search/commits`
  (`graphql::search_repos`).
- **`type` is one of the read keys**, for the issue list's issue type. It only narrows a list.

## What is not changed

Code, repository and user searches stay off, the chat's repo included (#8310 asks whether a
code search scoped to it may be carried; that is a ruling of its own). The `advanced_search`
key stays refused: gh 2.106 does not send it while GitHub's schema has no `ISSUE_ADVANCED`.
