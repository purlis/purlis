### Added

- **A page and a chat read a GitLab repo's milestones too.** `purlis.forge_milestones` and the
  chat's `forge_milestones` tool answer for a clone on GitLab as they do for one on GitHub, each
  milestone with its open and closed issue counts, instead of refusing it. GitLab keeps no counts
  on a milestone, so each read asks GitLab once per page and once more per milestone; a
  subscribed page still asks at most once a minute. A failure names GitLab and `glab` (#6476).
