# Amended 2026-12-24: a native SSH host may hold a scoped forge token, and is sent sign-ins

**Ruled by the person on 2026-12-24. Built by #10267.** The rules of the token and of the route it
serves are [ADR 0128's amendment of the same
day](../0128/2026-12-24-a-native-host-may-reach-the-forge-with-a-token-of-its-own.md).

- **V9, for a native SSH host.** Was: *"A runner holds no forge sign-in"* ([amended
  2026-11-20](2026-11-20-01-a-runner-holds-no-forge-sign-in.md)). Now: that still holds for every
  runner, a native host included: the person's sign-in never leaves their desktop. A native host may
  hold a **token of its own** beside it, which the person made for one project's repos and pasted
  in the window. Docker and cluster runners hold none.
- **Sign-ins and vault values.** The amendment of 2026-12-23 sent a native host none of this
  machine's sign-ins. Now it is a person's own pool under a Docker pool's conditions: paired from
  this desktop, its host key confirmed, and no chat run there without the sandbox. A standing yes to
  a vault value is bound to the machine, its host key, the purlis there and its link key, so a
  change of any of them asks again.
- **What is not offered there yet**: signing in or out in a terminal, for a harness purlis cannot
  drive in place. The page says to do it on the machine.
