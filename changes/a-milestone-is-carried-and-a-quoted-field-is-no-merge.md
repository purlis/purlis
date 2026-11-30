### Fixed

- **`--milestone` works through a chat's forge route.** `gh issue create`, `gh pr create` and
  `gh pr edit` with `--milestone "<title>"` are carried when the milestone is one of the same
  repo's, instead of being refused as labels named by id or as another repo. A milestone the
  forge can't place in that repo is refused with a reason about milestones that names the REST
  way by its number (#8360).
- **The merge guard names the quoted form of a shell-filled field.** An unquoted
  `-f milestone=$m` stays held, since the shell can split it into another method, and the refusal
  now says to write `-f "milestone=$m"`, which passes on an issue call (#8361).
