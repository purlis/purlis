### Changed

- **A Repos view row on no branch shows its last commit too.** A folder whose `HEAD` is detached
  shows the commit `HEAD` names, read the same way and within the same limits as a branch's
  (#9112).
- **A row says why it shows no last commit when its clone borrows objects.** purlis does not read
  objects from a clone that borrows them from another folder (`objects/info/alternates`). Where
  that is why a commit is missing, the row now says "Its last commit is not shown: its clone
  borrows objects from another folder." (#9112).

### Fixed

- **A no-break space or an ideographic space in a title now parts words.** One-line titles,
  commit subjects among them, used to drop a no-break space (U+00A0), an ideographic space
  (U+3000) or any other Unicode space and join the words on either side. Each is now said as a
  plain space (#9112).
