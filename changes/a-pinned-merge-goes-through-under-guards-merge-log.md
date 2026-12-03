### Fixed

- **Under `guards.merge = "log"` a chat's merge goes through, whichever way it sends it.** A REST
  merge naming `merge_method=merge` raised an Ask, and `gh pr merge` was refused with nobody
  asked, because purlis read the merge method's value `merge` as a bot's merge label. Both are now
  carried and logged under `log`, and asked for under `enforce`. A merge goes through only pinned
  to its head (`sha`, or `gh pr merge --match-head-commit <sha>`): one that is not is held in
  every mode (#8712).
