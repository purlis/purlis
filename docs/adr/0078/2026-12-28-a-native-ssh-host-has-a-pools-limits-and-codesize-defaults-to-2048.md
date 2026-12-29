# Amended 2026-12-28: a native SSH host has a pool's limits, and codeSize defaults to 2048 MiB

*Built by #10847.*

The amendment of [2026-12-23](2026-12-23-a-native-ssh-host-runs-chats-without-a-container.md) made
a machine reached over SSH a pool, and its row held no limits. A chat start there was held to
purlis's defaults, and its refusal named a setting neither the pool's page nor `purlis pool limit`
had.

1. **A native SSH host holds the limits any pool has**: `profileSize`, `profileFiles`, `codeSize`,
   `codeSendTime`, `signInWait` and `answerWait`, set, proposed by a chat and shown as a Docker
   pool's are. It holds none that shapes a runner, since purlis makes none there, and no
   `vouchWait`, since no cluster vouches for it. Each of those is refused in words of its own.
2. **Its link leaves this machine**, so `codeSource` does there what it does on a remote Docker
   pool. Its default stays `link`.
3. **`codeSize` defaults to 2048 MiB**, from 1024. A send of purlis's own repository needed 1167 MiB
   on 2026-12-28, so a new pool of any kind refused the first chat of the project purlis is built
   in. A pool whose limit the person set keeps it, and a team's highest still holds.
4. **Going back a version**: a purlis from before this refuses `runners.json` while a native SSH
   host's row holds a limit, as it refuses any key it does not know. Resetting the host's limits
   first lets it read the file.
5. **What does not move**: a runner before session protocol 1.65 takes at most 1 GiB whatever the
   limit is, and what a runner writes back stays held to 1 GiB and 10 minutes. `codeSendTime` stays
   10 minutes: a send cut off is resumed, so a slow link costs another try and not the code.
