### Fixed

- **Removing a workspace, or taking a repo out of one, no longer deletes commits that are nowhere
  else without naming them.** purlis looked only at the branch that was checked out, and only
  where that branch had an upstream. It now names every branch whose commits no remote branch
  has, commits on no branch, branches that came back from a runner, stashes, and work in a
  submodule: "svc: 3 commits on fix-login that no remote branch here has". It also reads a
  repository that sits beside the repo of its name in `repos/`. A branch that was squash-merged, a
  branch with no commits of its own and a clone that is fully pushed still go without a question.
  A repo with no remote is named, because its commits exist only on this machine. If something is
  committed after you were shown the list, Delete it anyway asks again instead of deleting it.
  (#11201)
