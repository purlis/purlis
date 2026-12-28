### Changed

- **A held merge says why in fewer words.** When a chat's merge waits for you because no chat in
  its lineage owns the branch, the chat is told so with the request's number. Only a merge held
  because the forge may delete the branch speaks of deleting it. A merge is also held when the
  forge doesn't say which request it is or which branch it merges into (#10647).
