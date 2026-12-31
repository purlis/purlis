### Fixed

- **A held merge offers Merge on a slow forge too.** Where the base branch's rules took longer than
  10 seconds to read each time, purlis never learned which checks are required and never offered the
  button. It now asks for the required checks on their own, and reads a GitHub repo's rulesets four
  at a time (#11078).
