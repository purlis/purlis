### Added

- **purlis says where a removed folder it kept aside is.** The Repos view keeps a notice for each
  folder purlis moved aside and could not finish removing, with its path, including one the
  deleting child kept because files changed while it was being removed; a terminal prune says the
  same line (A4.2b, #8160).
- **`purlis doctor` lists what purlis left in its trash.** Folders it began to remove and left,
  each with its path and size; something standing where a removed folder was; and that folders
  are deleted at normal priority because this system refused the background class (#8160).

### Fixed

- **A prune no longer says the app deletes a folder its child refused.** Where the deleting child
  refuses a removed folder, the terminal says purlis cannot delete it and that `purlis doctor`
  lists it (#9065).
- **A copy of a project no longer keeps branch folders locked for removals it does not hold.**
  Its first recovery unlocks a git registration purlis locked for a removal mark that only the
  original has (#8160).
