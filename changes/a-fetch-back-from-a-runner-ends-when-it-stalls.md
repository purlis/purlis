### Fixed

- **A fetch back from a runner whose link goes quiet ends after half a minute**, said as a
  stalled fetch from the runner, never as a code send. Before, it waited out its whole ten
  minutes. A large repository's fetch still waits as long as the runner takes to bundle it
  before the first byte comes (#8497).
