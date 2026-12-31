# Amended (2026-12-31): a sign-in waits for the person, and forwards in SSH settings stop only a pool with Docker

Corrects §2's probe, §3's use of `known_hosts`, and the forwards' rule of the amendment of
2026-11-12. The rest of this record stands. **Decided in implementation, to be confirmed.**

## What changes

- **A run that signs in has 120 seconds**, where it had 30: a sign-in can wait on the person, for an
  SSH agent's approval or a security key's touch. Setup says so while it waits. A run that signs in
  nowhere (`ssh -G`, `ssh-keygen`) keeps its 30 seconds, and a machine that doesn't answer on its
  port is still told in 5. A forward, which signs in too, is waited for as long. One that didn't
  finish in time is a cause of its own, so Check again holds to the key the person confirmed. Two
  waits stay shorter: ssh gives up on a jump host after `ConnectTimeout` (10 seconds), which counts
  the jump host's own sign-in, and the check before a link has `CHECK_WITHIN` (60 seconds) in all.
- **Forwards in a person's SSH settings are refused only for Docker.** A machine reached without
  Docker opens no forward of purlis's, and each of its runs passes `ClearAllForwardings=yes` and
  `Tunnel=no`, so theirs are cleared. `SessionType`, `StdinNull` and `ForkAfterAuthentication` are
  refused for both, as each would end the link's own session.
- **The probe looks in the account's home folder last**, for the Docker a person runs as
  themselves: Docker Desktop, OrbStack, Rancher Desktop, Colima (`default` first), then Lima.
- **An authority the person's SSH trusts is told, and is never a match.** A `@cert-authority` line
  vouches for keys by certificates, which purlis doesn't read. Connect says the person's SSH trusts
  an authority for the machine and that purlis can't check the key by it.
- **A machine without Docker is met as one with it is.** A refused sign-in is found before anything
  is installed. A machine whose host key another pool pins is refused before the install too, where
  the person's SSH settings lead both to the same account at the same address, through the same jump
  host. The key alone isn't enough: machines made from one image share it.
- **A runner whose name is taken on the engine is made under another.** An add that was stopped
  leaves a container and a home volume of the pool's name, and so does Forget it here (amended
  2026-11-17), whose home may hold conversations. Neither can be told from the other there, so
  nothing is removed, and the new runner is named as one made again is.
