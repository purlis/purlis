### Changed

- **An open resolve keeps up with the remote.** When the remote gets newer commits, purlis makes
  the resolve folder again if nothing in it was edited and no chat you started for it is open, and
  the Saving view says when. Otherwise the folder stays as it is, and the Saving view says how many
  commits it is behind. An open resolve has one entry in Notices, with a way to Saving. The title bar says how many
  files wait to be resolved, or that a resolve is open (#10581).

### Fixed

- **Continue no longer loses what you settled when the remote has moved.** purlis commits your
  resolution first, then brings the newer commits in with a merge. If those change the same lines,
  a new resolve opens with your resolution in it. The same goes for a save made here while you
  were settling: it no longer asks you to abort and start again (#10581).
