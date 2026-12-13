### Fixed

- **A merge that went into another base than you were asked about now stays in the Inbox.** The
  warning used to vanish with the ask's row. It is now an Inbox update, the chat is told what
  happened, and a merge whose base could not be read afterwards says so instead of passing as
  merged as asked.
- **A chat can't change the base of a request while your merge of it is still being made or is
  waiting in a merge queue.** Before, a chat that ended mid-merge, or a request already queued,
  let a retarget through.

### Changed

- **A merge ask says "The repo's lock does not cover main"** where it used to say "No ruleset on
  main", and where the lock can't be read it says why. A press now merges only while the lock
  is as purlis last read it for the ask, so a new bypass added in between asks you again. The
  ask then says the lock changed and points at the lock row in Settings › Project › Repo locks,
  which names the gaps.
- **The watch of waiting merge asks no longer reads each repo's lock every 30 seconds**, which
  spent much of your forge's hourly budget. The ask, Merge's second question and the press each
  still read it.
- **Project readiness's branch check is now called "Merges into the default branch gated by a
  rule"** and points at the lock row in Settings › Project › Repo locks, which says whether
  purlis's lock covers the branch.
