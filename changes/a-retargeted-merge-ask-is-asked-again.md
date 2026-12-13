### Security

- **A held merge whose base moved is asked of you again**, even once the base is put back.
  Merge already merged nothing into a branch the request was not asked about; now a press that
  finds the request retargeted also takes away the ask's "asked once more" mark, so a chat that
  moves the base and back between your presses cannot have a later press merge it unasked
  (#7213).
