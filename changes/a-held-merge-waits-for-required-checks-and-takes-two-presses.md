### Fixed

- A merge a chat asks for takes two presses again: Merge or Enqueue, then one yes. A read of the
  forge that came late, or checks that passed meanwhile, no longer sends you back to the start.
  Where something you decide on did change, the refusal says what. The row now judges the checks by
  the ones the base branch requires: it says which it waits for and offers no Merge or Enqueue until
  they pass, and it names a failed check that isn't required as that (#10785).
