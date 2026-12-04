### Fixed

- **A once grant is no longer used up by a forge request that is then refused.** A request
  that names one act twice, such as two branch updates of the same pull request, now uses one
  grant. A request refused because purlis cannot use your forge sign-in no longer spends a grant.
