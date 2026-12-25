### Fixed

- **Changing what a pool runs keeps its sign-ins.** When nothing on the pool's old runner is
  left to finish or bring back, the sign-ins that can move are on the new runner by the time the
  change is done. They used to follow up to five minutes later, and a chat started before that was
  refused as not signed in. Before you press *Change runner*, the window now says when sign-ins
  move and why they may wait. A sign-in you are in the middle of in the window keeps the old
  runner until it ends; one you do in a terminal does not (#10410).
