# Amended (2026-11-28): the fixture gate is one step, not one per fixture

Records the choice that [#8009](https://github.com/purlis/purlis/issues/8009) made, on top of the
amendment of the same day that pins the other machines' images by digest. The rest of this record
stands.

**One fixture that cannot be had skips all four machines and both suites, from one step.** The job
is red either way, and its cause is the one error naming the fixture. Gating each machine on its
own image would run what remains, but the fault suite needs the pool's machine and the systemd
machine together, rootless Podman's machine signs in with the pool machine's key, and the usual
cause, a registry or mirror that does not answer, takes every fixture at once: four gates would add
four steps to read for a partial run that is red anyway.
