### Fixed

- **A chat that outlives several restarts of its session host reaches no more than it did just
  before the last one.** A repository its machine's token lost at one restart no longer comes back
  at the next, and a branch protected at one stays protected. If its way to GitHub or GitLab can't
  be opened again at one restart, it stays closed until you restart the chat (#10603).
- **A chat whose session host crashed keeps its way to GitHub or GitLab** when another purlis on
  that machine cleans up before the host is back (#10603).
- **A chat that ended its session, went on and then crashed shows as failed**, not done, in a window
  that connects later (#10603).
