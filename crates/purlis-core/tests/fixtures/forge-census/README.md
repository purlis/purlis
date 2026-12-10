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

## GitLab (G9b-A, part of #7795)

`gitlab.tsv` is the same verdict on GitLab: every method and path GitLab's REST description has
for one project (`/api/v4/projects/{id}`, and three NuGet routes that name it `{project_id}`), the
routes the proxy carries that the description lacks (`gitlab-rest-carried.tsv`), every field of
GraphQL `Project`, and every mutation, for one recorded project (`acme/app` on gitlab.com,
project id 42). Every mutation, not only those that take a `projectPath`: the proxy refuses a
mutation by its name, so the whole list is the whole picture, and the global-id note mutations
(`createNote`, `updateNote`, `createDiffNote`, `createDiscussion`, `discussionToggleResolve`)
appear with the rest. The test
`the_forge_census_holds_the_proxys_verdict_on_every_gitlab_project_route_and_field` writes it
again and fails on any difference, as the GitHub table's does; `FORGE_CENSUS_BLESS=1` writes both.

| Column | What it holds |
|---|---|
| method | The HTTP method, `QUERY` for a `Project` field, or `MUTATION` |
| path | The description's path template (one row per form of an optional group), `Project.<field>`, or the mutation's name |
| verdict | `allow` or `refuse` |
| rule | The `Class` an allowed request is audited as, or the `Refusal` |

This census changes no verdict. The gap rows of `docs/research/forge-route-gitlab-gaps.md` appear
with the verdict they have today, and the later G9b tickets move them.

### How a GitLab row is asked

- The project is named as `glab` names it, its path URL-encoded (`acme%2Fapp`). Each other path
  parameter is filled with one fixed value (`sample` in the test): an iid or id is `1`, `{sha}`
  is a whole commit id, `{ref}` and `{branch}` are `feature`. A `*splat`, which may hold a `/`,
  is sent as one concrete segment (`splat` in the test: `1.0.0` for a package version, `dir`
  otherwise), never as its name.
- A group the description writes in parentheses is optional (`(-/)search`,
  `(ref/{ref}/)trigger/pipeline`, `latest(/)(*suffix_path)`). Such a template is two routes, each
  a row of its own, its path written out: every group left out, and every group in.
- A write is sent with the body `{}`, as on GitHub. **An `allow` on a write is the verdict for an
  empty body.** What a body's text or keys may change (a quick action in a note, a merge command,
  a parent key that puts an issue under an epic, labels named by id) is tested in the proxy's own
  tests, not here.
- A `Project` field is asked alone in `project(fullPath: "acme/app")`, with its required
  arguments, and an object selects only `__typename`.
- A mutation is sent with only the input keys it must give, and `projectPath` where its input
  takes one. An enum gets its first value, an input object `{}`, and a global id
  `gid://gitlab/<Type>/1` (a `NoteableID` names a merge request). The census's object lookup
  (`InTheProject` in the test) places every global id in the recorded project, as an object of
  the type it names, so such a mutation shows the verdict on the mutation itself for an object of
  the project's own. An object of another project, or one the forge does not answer for, is
  tested in the proxy's own tests, and G9b-B's rows (the app's lookup) in the app.
- The policy is bare, as on GitHub.

### Where the GitLab inputs come from

Both were fetched by the person on 2026-12-10. Neither is vendored whole (2.4 MB and 9 MB):
`tools/forge-census-gitlab.mjs` keeps only the columns the census needs, and refuses an input
whose sha256 is not the one the TSV's header pins, unless a newer one is named with `--pin`. The
date in each header is the input file's modification time.

- `gitlab-rest-operations.tsv`: method, path and operation id, from `doc/api/openapi/openapi_v2.yaml`
  of `gitlab-org/gitlab` at master, sha256
  `45c27213588728c61a1b088faf0bb7ced6918169b9c722becb22f82a9fb238e6`. GitLab marks this
  OpenAPI 2.0 file deprecated (it "no longer receives updates"), and **it describes only part of
  API v4**: it has no notes (only their award emoji), discussions, labels, milestones, approval
  rules or merge trains routes. Pinning `openapi_v3.yaml`, which GitLab generates from its Grape
  definitions, so that a new GitLab route shows as a diff, is #9427.
- `gitlab-rest-carried.tsv`: purlis's own list, kept by hand, of the routes the proxy's GitLab
  tables (`forge/proxy/rest.rs`) carry and the v2 file lacks, in GitLab's spelling, and of the
  writes beside them that the tables refuse. The test
  `every_gitlab_route_the_proxys_tables_name_has_a_census_row` reads the tables from the source
  and fails on a pattern that no row of either file asks, so a route the proxy carries is never
  left unpinned.
- `gitlab-graphql-fields.tsv`: an introspection of gitlab.com's `/api/graphql`, sha256
  `6621e58c35b4e1b922a307ee321889a5353f91a5dc9d9dcba737b0543f3dd7a8`.

**What is vendored, and under which licence.**

- Only interface identifiers are vendored: the method, path template and operation id of a REST
  operation; field and mutation names; argument names and types; whether a field is a leaf or an
  object. No summaries, descriptions, examples or deprecation texts are copied.
- `gitlab-org/gitlab`'s `LICENSE` places `doc/` under CC BY-SA 4.0. The GraphQL schema is
  generated from code (MIT for the Community Edition, the GitLab EE licence for `ee/`). Neither
  file is vendored whole.
- Vendoring identifiers alone follows the steward's ruling of 2026-12-10.
