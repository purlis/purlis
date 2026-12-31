### Fixed

- **A diff you are reading stays put while its branch moves.** The parts you unfolded stay open and
  the line you are reading stays where it is, when an agent commits or edits files under it. At
  the very top of a diff you stay at the top, so you see what is added above. Before, each move of
  the branch drew the diff again from the start (#11107).
