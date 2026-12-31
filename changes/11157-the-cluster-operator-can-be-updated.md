### Added

- **Pool setup offers to update an older cluster operator** (#11157). When another operator runs than
  the one this purlis installs, Install says so and offers Update the operator. It is never done by
  itself, and an operator that a newer purlis or somebody else installed is left as it is.

### Changed

- **Pool setup installs the cluster operator image its release names, where it names one** (#11157).
  Under Options you can still name a mirror that holds the same digest. A build that names no image
  says so and asks, as before.

### Fixed

- **Install says when the cluster operator isn't really running, and why** (#11157): the cluster's own
  reason, or the operator's last words.
- **The signing key's public half is kept before the key is made** (#11157), so purlis closing in
  between no longer costs you a paste.
