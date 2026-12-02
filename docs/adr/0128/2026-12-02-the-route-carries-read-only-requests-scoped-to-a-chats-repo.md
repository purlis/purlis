# Amendment 2026-12-02: the route carries read-only requests scoped to a chat's repo

Amends [ADR 0128](../0128-your-sign-in-brokered-one-approach-for-every-forge.md), D3d (the REST
allowlist) and D3e (the GraphQL tables), and the amendment of 2026-11-22, "the route carries a
chat's CI and land reads". Field reports #8569, #8618, #8619, #8621, #8622 and #8624.

## What was wrong

- A compare whose head is a branch with a `/` in its name (`main...runner-image-base/pins`) was
  refused as a request the route does not carry: only a compare of two segments was read.
- A GraphQL field that is not on the tables was refused as `GraphqlOtherRepo`, so a chat reading
  its own repo was told the repo was not its own (#8569, whose query asked a connection for a
  field only its `nodes` have). The amendment of 2026-11-22 left this word to be renamed.
- A steward could not learn why a pull request left the merge queue (#8624): the timeline was
  off, and nothing else carried the reason.

## The decision

- **A compare's base and head are everything after `compare/`**, joined back with `/`. Each side
  is read as before (`rest::side_is_own`): a bare branch, or `owner:branch` naming the repo's
  owner. A branch's name is not read for the route's words, so `main...fix/hooks` is a compare,
  not the repo's hooks.
- **`GET /search/commits` is read as `GET /search/issues` is**: carried when `q` names the
  chat's repo by exactly one lower-case `repo:`, with no organisation, user, owner, team or
  enterprise qualifier, no boolean operator and no parenthesis (`graphql::search_repo`). Code,
  repository and user searches stay off.
- **A pull request's or an issue's `timelineItems` is on the GraphQL tables, with two types of
  item: `AddedToMergeQueueEvent` and `RemovedFromMergeQueueEvent`** (who, when, and the reason it
  left). Any other item is refused where a fragment names it, and a `__typename` alone says only
  what kind each item is. An item that names another repo's content (a cross-reference, a
  connection, a duplicate mark, a transfer) is refused as another repo's.
- **REST's `issues/{n}/timeline` and `issues/{n}/events` stay off.** A timeline's
  `cross-referenced` item carries the referencing issue whole, title and body, whatever repo it
  is in, and the proxy does not filter answers. The merge-queue reason is read through GraphQL.
- **A GraphQL field or type not on the tables is `GraphqlFieldNotCarried`**, whose advice says
  so. `GraphqlOtherRepo` is kept for a document that names another repo, an object of one, a
  search not scoped to the chat's repos, and the fields and types known to reach beyond the repo
  (`organization`, `user`, `repositories`, a cross-reference's `source`…). A document whose shape
  cannot be read (a leaf with a selection, an object without one, a fragment never defined,
  deeper than the limit) is `GraphqlParse`.
- **An argument or an input object key given twice is refused as `GraphqlParse`** (#8418).
  `graphql-parser` keeps one of two same-named keys and the forge may read the other, so the
  route no longer depends on the forge refusing the document.

## What is not changed

Every mutation is decided as before: a read is never a way to write. A search must still name
the chat's repo; `org:`, `user:`, `is:` without `repo:`, `OR`, `NOT`, a negated or a capitalised
qualifier, and a second `q` stay refused.
