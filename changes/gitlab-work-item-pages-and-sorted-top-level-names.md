### Fixed

- **A GitLab issue's work-item page is the page its words name.** gitlab.com now gives an
  issue's page as `/-/work_items/N`. A link in a chat whose text says `team/app#5` and that
  leads to `https://gitlab.com/team/app/-/work_items/5` now opens without asking, as the
  `/-/issues/5` form already did. A repo's top-level names are now read in name order on both
  forges, so a stack probe answers the same on GitHub and GitLab (#8842).
