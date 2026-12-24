# Amended 2026-12-22: a pool's new runner names the profiles to sign in again

**Built by #10174.** It leaves the person's ruling of 2026-10-30 (*one runner holds a sign-in at a
time*, [2026-10-30](2026-10-30-a-sign-in-follows-a-pools-runner-only-once-the-old-one-is-idle.md))
and their ruling of 2026-12-20 (*a pool's runner is made again only when needed*, ADR 0078) as they
are. Items 1 to 5 are *decided in implementation, to be confirmed* (D-10174-1 to D-10174-5).

**Why.** An update past the runner contract made a new runner with only a line in the app's log,
and Update runner and a change of image warned that chats would ask to sign in without saying for
which profiles. A profile was then found signed out, with nothing saying why.

1. **No sign-in moves sooner.** A new runner does not take the old one's sign-ins while that one
   has chats: a copy then would leave two runners holding one sign-in, which the ruling of
   2026-10-30 forbids. The one path a sign-in moves by is still the drain's carry, runner to runner
   of one pool on the Docker host, never through this machine and never where a chat can read it.
2. **The new runner names the profiles to sign in again.** Just before a runner takes another's
   place (an update, Update runner, a change of image, a change of limits), purlis asks the old one
   where each profile chosen for the pool stands, by the harness's own check, fetching nothing.
   The names of those signed in are kept with the new runner's row (`sign_in_again` in
   `runners.json`). They are names alone: no credential, and nothing of one, is read or kept.
3. **A runner that cannot say names every profile chosen for its pool.** A suspended runner is not
   woken to be asked, and one made again after its container was removed outside purlis cannot be.
   A profile the runner answers it cannot tell of, as an older purlis does, is named too. One may
   be signed in, and none is on the new runner. A pool no profile was chosen for names none then.
4. **The window says it, before and after.** The two presses name the profiles signed in there
   now. After any of these, a Notice names the pool and its profiles. A name goes as the profile is
   signed in or out on the pool, as the new runner answers that it is signed in or cannot tell (a
   chat on it starts then), or as a drain carries its sign-in there: only the names that runner
   could have brought.
5. **A drain that carries nothing leaves the names.** Where a chat ran without the sandbox, the
   users differ or Docker failed, the old runner goes with its sign-ins, and before this only the
   log said so. The names stay with the new runner until each profile is signed in there.
