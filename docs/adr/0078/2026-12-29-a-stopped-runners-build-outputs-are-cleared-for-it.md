# Amended 2026-12-29: a stopped runner's build outputs are cleared for it

Amends the amendment of the same day by which a runner clears its own. Issue #10754, built as
D-DISK-1 of [`docs/disk.md`](../../disk.md) says. The session protocol does not change.

1. **A runner of a Docker pool that is stopped has its home cleared by a short-lived container.**
   The container is of the pool's image as it is now, so a runner too old to clear itself is cleared
   by the present rule. It runs `purlis clear-stopped-home`: one look of the clearing a runner's own
   host runs, with the same order, the same questions before each folder, the same marks and the
   same line in the runner's event log. Nobody is open there, and a chat has ended only where the
   records of every host that knew it say so.
2. **It is given the home and nothing else**: no network, no capability, no credential, no socket
   and no variable, its root read-only. The home is mounted where the runner has it, since the
   records in it name their folders whole. A pool whose image has another home or user than the
   stopped runner leaves it as it is.
3. **Never two writers.** One container name on the engine, made from the home volume's name, is the
   lock. A clearing takes the name, then asks whether the runner runs, and only then starts. **A
   start stops the clearing**, because it can always go on later and a person waits: it removes the
   clearing's container and holds the name with a container that never runs until the runner does.
   Where a clearing cannot be stopped within ten seconds, the start is refused and says so. A
   second desktop finds the same name. Once the runner runs, its start removes whatever has the name
   by then, so one that slept and lost it stops the clearing that took it. While a clearing runs,
   its desktop asks every five seconds whether the runner does, and ends the clearing then: a
   person's own `docker start` takes no name.
4. **Nothing left behind blocks the runner.** A clearing ends itself after ten minutes and its
   container goes with it, also where the desktop that started it has quit. A start takes the name
   from whatever has it. A clearing cut short is settled by the next one, or by the runner's own
   host as it starts.
5. **Once a stop.** The desktop keeps the end of the run after which it cleared a home, as Docker
   says it, so a runner that ran since is cleared again. The same stop is cleared again only when an
   ended chat's outputs have been unused for their hour, or when the engine's disk is low and
   outputs were left that only a low disk clears.
6. **When.** Draining runners after each look's drains; a pool's own suspended runner after the look
   for a new version. **No look waits for a clearing**, which starts once the look has ended its
   links to runners gone. A desktop has one such pass going at a time: a look that finds one going
   starts none, and what it would have cleared waits for the next look of its kind.
7. **Doubt keeps the outputs.** A record, a claim or a folder that cannot be read keeps them, however
   low the disk. Without the engine or the image the runner stays as it is and the log says why; the
   image is never pulled for this.
8. **Only Docker pools.** A cluster pool's suspended runner has no pod and its volume is not mounted
   for this. A machine without Docker is cleaned by its own host.
