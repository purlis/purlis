### Changed

- **The Repos view shows each branch folder at once when a project reopens** (#8150). It draws what the
  last launch read, marked as not read again yet, while purlis reads every folder behind it, so
  the view no longer waits for git. A folder git no longer lists is dropped from what is kept.
  And with no window showing the Repos view, purlis asks git for no folder's uncommitted changes.
