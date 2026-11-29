### Added

- **A stall says what the terminals took, and each stall can be named to its cause.** A stall in
  `slow.jsonl` now carries `terminal_ms`, the time the terminals spent parsing what they were
  written, beside React's `render_ms`, and each stall is stamped into a Web Inspector timeline
  while one is being recorded. `node tools/stall-causes.mjs <slow.jsonl> [<timeline.json>]`
  names each stall of 200 ms or longer to a pane mount, React's render, xterm, layout or the
  collector, with a reference into the log and the timeline, and counts the ones it cannot name.
  Without a timeline, or with one that holds no record of them, layout and the collector are not
  measured, and it says so. The shape of a timeline Web Inspector exports is not yet checked
  against a real export (FS-W9, #7899).
