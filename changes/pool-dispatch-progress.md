### Added

- A dispatch to a pool now tells the chat that asked how its start is going, so it no longer
  waits blind: that the person approved it, each stage as the start reaches it, and while the
  code is sent, at most every 30 seconds, how much has gone, its rate, the time it needs and when
  it gives up. Stages it has not read yet are folded into the latest. The dispatch's card shows
  the code sent as a bar, with its rate, the time it needs and when it gives up (#9928).

### Fixed

- A pool start that stops now tells the chat that asked where it stopped, why, and the one
  change that lets it start, such as raising the pool's Longest code send or Largest code sent
  to a runner on its Pool page. A send the runner gave up on is said as that limit, not as a bare
  `out_of_time` (#9928).
- A dispatch that waited for the person's Approve, or was starting, when purlis closed is now
  told to its chat as lost at the next launch, so the chat can dispatch it again (#9928).
