# The forge verdict census

`github.tsv` is the forge proxy's verdict (`ChatPolicy::decide`) on every method and path GitHub's
REST description has under `/repos/{owner}/{repo}`, and on every field of GraphQL `Repository`,
for one recorded repo (`acme/app`). Spec #8825 §6.5, ticket #8827.

| Column | What it holds |
|---|---|
| method | The HTTP method, or `QUERY` for a GraphQL field |
| path | The description's path template, or `Repository.<field>` |
| verdict | `allow` or `refuse` |
| rule | What decided: the `Class` an allowed request is audited as, or the `Refusal` |

The test `the_forge_census_holds_the_proxys_verdict_on_every_github_repo_route_and_field`
(`tests/it`) writes the table again and fails on any difference, listing the rows that moved. When a
change is meant to move a row:

```sh
FORGE_CENSUS_BLESS=1 cargo test -p purlis-core --test it the_forge_census
```

Read the diff, and say in the pull request which rows moved and why. A wrong verdict found in real
use (the escape ratchet, spec §2) is fixed with its row corrected, and the PR names the bug.

## How a row is asked

- Each path parameter is filled with one fixed value (`sample` in the test): `{pull_number}` is `1`,
  `{branch}` is `feature`, `{ref}` under `git/` is `heads/feature`, a sha is a whole commit id.
- A write is sent with the body `{}`. A verdict that reads the body (a pull request's head, a
  dispatch's ref) is the verdict on an empty one.
- A GraphQL field is asked alone, with its required arguments, and an object or connection selects
  only `__typename`: the row is the verdict on the field itself, not on what is below it.
- The policy is bare: the chat owns no branch, holds no tip and no held head, may dispatch no
  workflow, and the merge guard is `enforce`. A verdict that depends on the body or on that state
  (a push to an owned branch, a dispatch of a listed workflow, a merge under `log` or `off`) shows
  only that case; the row says nothing of the others, which the proxy's own tests cover.

## Where the inputs come from

- `github-rest-operations.tsv`: the method, path and operation id of every operation, from the npm
  package `@octokit/openapi` (`generated/api.github.com.json`, GitHub's `github/rest-api-description`
  with Octokit's extension). **MIT License**, Copyright (c) 2020 Octokit contributors; the
  description's own `info.license` is MIT, as is `github/rest-api-description`'s. Its header names the
  package version and the tarball's sha256. Only these three columns are vendored, not the 13 MB
  description. `tools/forge-census-rest-operations.mjs` writes it again from the package's tarball,
  which it hashes itself: it refuses a tarball whose sha256 is not the one the header pins, unless
  a newer one is named on purpose with `--pin`.
- `crates/purlis-core/src/forge/github/schema.graphql`: GitHub's public GraphQL schema as
  `octokit/graphql-schema` publishes it (MIT License, Copyright (c) GitHub 2025), already vendored
  for the crate's own queries. `src/forge/proxy/schema/tests.rs` checks the proxy's field tables
  against the same file.
