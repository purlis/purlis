# Amended 2026-12-16: a draining runner's code is seeded into its successor before it is removed

**Built by #9359**, decision D13 of the code-to-runners effort. It adds to
[2026-10-20-04](2026-10-20-04-a-pools-runner-follows-the-desktops-version-side-by-side.md), whose
item 2 says a draining runner "is removed, container and home, once no chat is left on it". That
stands, word for word. Between "no chat is left" and "removed", the branches it holds are now
copied into the pool's runner, as
[ADR 0095's amendment](../0095/2026-12-16-the-drains-carry-also-seeds-the-successors-code.md)
records.

The copy runs for at most the pool's `codeSendTime`, the limit a send of code to a runner
already has, on a clock of its own: it is not taken from any send's. A copy that runs out of
time or fails does not keep the draining runner.
