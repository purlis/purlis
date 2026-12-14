# Amendment 2026-12-05: a probe proves forge calls on a pool

Amends [ADR 0128](../0128-your-sign-in-brokered-one-approach-for-every-forge.md), D9 (desktop
forwarding), after the amendments of 2026-12-03, "a runner's chat forwards its forge calls over
its link" and "a runner opens doors for its chat's forge route on the desktop", and that of
2026-12-04, "a pool runner's chat takes its project from the desktop's start" (#8734). Decided by
the steward on the design for #8288 (option 1), and in implementation.

## What was open

A pool's Try it said a pool runner's chat reaches the forges with the person's sign-in, and
nothing proved it: the runner might still be on the token connection it had before. A chat's own
`gh` and `git push` would prove it, but a chat's words are a harness's output, which nothing reads
to decide anything (ADR 0076). A pool runner's link is bound to the key it was proved with, so a
probe can reach the desktop's route only through that link.

## The decision

1. **Try it proves `gh` and `git push` with a Probe program on the pool's runner, judged only by
   its exit code.** `ProgramKind::Probe` runs a fixed script by `/bin/sh`: `gh api user`, then a
   `git push --dry-run` of the commit the clone its start names is at, to
   `refs/heads/purlis-try-it` on the one repository its route records. The probe pushes to the
   route's own repository and ignores the clone's hooks and remote settings: it pushes from a
   bare repository of its own that borrows the clone's objects, and ignores every git config but
   its own, the global and the system ones included. It exits `0` where both pass, `10` where `gh`
   fails, `20` where the push fails and `30` where it could not be set up (the clone cannot be read
   or has no commit, a temporary folder, a bare repository or the borrowed objects), which proves
   nothing of the forge. Any other exit, and
   any signal, is read as "did not finish": never a pass, and never a failure of the forge
   (`purlis_session_protocol::probe`, shared by the runner and the desktop). Nothing it prints is
   kept or read. Its outcome is its program's end (`Pushed::Ended`), which already reaches the
   desktop over the link. It is armed with nothing of a harness: no hooks, no skills, no first
   message, no settings. A shell on the pool wired to the route was rejected: it would wire the
   person's own shells on a pool to it.
2. **A Probe runs only in a sandbox wired to the desktop's route.** It is composed through the
   profile its start names, so it runs in that profile's sandbox, and `with_forge_route` wires
   that sandbox to doors of its own, as a runner chat's is. Its `gh` keeps its settings in its own
   temporary folder, never the runner's home. A Probe is refused, with nothing started, where it
   would prove anything but the desktop's sign-in: with no sandbox; in Claude Code's own sandbox,
   which holds Claude Code alone; with no forge route in its start; on a host that opens no forge
   streams; and where its doors do not open. That last differs from a chat, which keeps the token
   connections it had where its doors do not open: a Probe on those would prove the runner's
   token. It is refused too with no clone; with a clone that is not there, or that is absolute,
   climbs out of its workspace or resolves outside it through a link; with a route that records
   no repository or several; and by a launch of the window's own words, as the runner composes
   every Probe. The runner's host refuses a start of any other kind that names a clone, a
   browser's included. The clone and the repository reach the script through `PURLIS_PROBE_CLONE`
   and `PURLIS_PROBE_REMOTE`, and are never spliced into it.
3. **The probe's route belongs to its own run, and is released when the probe ends.** The runner's
   host ends a Probe's confinement as its program ends, before anyone is told it ended, and the
   doors held with it go: no forge stream can be opened for it afterwards. It ends it once its
   own state is let go of, as a confinement tells the host what it reached as it ends. A chat's
   confinement still stays until the chat is closed. On the desktop, the route is the guard of the
   probe's run, held while `run_probe` waits, and let go of when the probe ends, when its start is
   refused and when it is cancelled. It serves the one repository the probe names and no other
   the project records. A Probe is no chat: it is not in the open-chat listing, it is not work in
   its project (so it makes no clone busy), and it blocks no forgetting of a profile.
4. **Session protocol 1.108, and an answer for older hosts.** `ProgramKind::Probe` and
   `StartProgram::probe_clone` are new in 1.108 (`PROBES_FORGE`). A host before cannot read the
   kind, so a desktop sends a Probe only to a host at or past it, and says itself that the
   runner's purlis is older.

## Phasing

Pull request 1 (#8288) is the protocol and the runner. Pull request 2 is the desktop's Try it:
the route of the probe's run, the Probe on the first clone of Try it's workspace that a forge
serves, its exit read as two lines (gh, push), and what a pool still on a token connection, or a
host before 1.108, says. Try it's own Cancel stops it; a check that runs out of time says it did
not finish, and the chat's proof is kept. A Probe is dealt no chat number. Pull request 3 runs
the probe on a real Docker pool against a stand-in forge, and closes #8288 and #8734: Try it on a
pool of the parity job's runner image, with the desktop's routes in front of the stand-in, says
both lines passed where the forge answers, `gh` failed where it refuses the person's call and the
push failed where it refuses the push, every call carrying the person's sign-in and nothing
pushed, and on the token connection where the desktop runs no routes. A window's link to a pool's
runner reads that runner's pairing in the config home it was opened with. With that, a chat on a
pool uses the person's sign-in, and Pool setup's Forge sign-in step says so, in place of the token
connection it named until then.
