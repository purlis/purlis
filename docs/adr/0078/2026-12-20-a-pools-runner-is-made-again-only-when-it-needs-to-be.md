# Amended 2026-12-20: a pool's runner is made again only when it needs to be

**Ruled by the person on 2026-12-20**, on #10066. **Built by #10066.** It amends the amendment of
2026-10-20, *a pool's runner follows the desktop's version, side by side*, and leaves ADR 0095's
amendment of 2026-10-30 (*one runner holds a sign-in at a time*) as it is. Item 1 is the person's
ruling. Items 2 to 6 are *decided in implementation, to be confirmed* (D-10066-1 to D-10066-5).

**Why.** Every dev build publishes its own runner image, so every update of the app made each
Docker pool follow: a new runner `<pool>-<digest8>` with a new, empty home volume. Its sign-ins
moved over only once the old runner had no chat left, which long-lived chats rarely allow, so
after each update a chat on the pool asked to sign in again.

1. **A pool's runner is made again only when needed** (the person's ruling). An update keeps the
   pool's runner while it still speaks the desktop's session protocol and keeps its runner
   contract: no new runner and no new home, so its sign-ins stay where they are. It follows only
   when the protocol or the contract needs it, or when the person presses **Update runner** on
   the Pool page, which says that a newer runner image is available. One runner still holds a
   sign-in at a time: a follow carries sign-ins only as the old runner drains, as before.
2. **The runner image says its runner contract in a label.** purlis's runner image carries
   `dev.purlis.runner-contract`, for example `session-1.link-1.runner-1`: the session
   protocol's major, the host link's major, and `RUNNER_CONTRACT`
   (`purlis_core::runnerimage`), which goes up whenever a desktop needs something an older
   runner cannot do. The Dockerfile writes it as a literal, and a test fails until it equals
   `runnerimage::contract()` of the same commit. A label can be read without running the
   runner, which may be suspended, and an image built on the runner image (the dev-lane image)
   keeps it. *Decided in implementation, to be confirmed* (D-10066-1).
3. **The window's look follows only where the label differs.** After an update,
   `pools::follow_when_needed` reads the label of the pool's current image and keeps the runner
   where it equals the desktop's. An image with another label, or none, is followed as before,
   so the first update after this ships still follows once, to an image that has the label.
   Where the label cannot be read, the pool follows as before. The person's presses (Update
   runner… on the Pool page, which asks first as Replace the runner… does, and Replace the
   runner… where a sign-in was refused, #5175) follow whatever the label says (`pools::follow`). A pool of a team's own image is still never
   moved. *Decided in implementation, to be confirmed* (D-10066-2).
4. **Cluster pools need no change.** The desktop never moves a cluster pool's image: the
   operator's Pool resource names it, so an app update remakes nothing there. *Decided in
   implementation, to be confirmed* (D-10066-3).
5. **A kept runner is driven as one of the desktop's own version.** Where a runner's purlis
   differs from the desktop's and its image says the desktop's runner contract, purlis signs
   profiles in and out there itself, offers no Replace the runner for it, and warns of no
   other version on its links. Before this, a runner was driven only at the desktop's exact
   version, which after every update would have asked for the very follow item 1 avoids.
   *Decided in implementation, to be confirmed* (D-10066-4).
6. **When `RUNNER_CONTRACT` rises.** It is the one way a release reaches runners updates keep,
   so it rises, with the Dockerfile's label, for a fix of the image's security (a CVE in its
   base, or the base's weekly pin), any fix of the runner's security in its `purlis`, any
   change to the plugin at `/usr/local/lib/purlis/plugin`, whose skills and hooks would
   otherwise go stale, and anything else a desktop needs that an older runner cannot do. A test
   records the digest of `runner-image/Dockerfile` and the plugin beside the contract in
   `runner-image/contract.sha256`, and fails at each change until that record is written again.
   The base's weekly pin, in `base.json`, is outside that digest, so it is raised by hand.
   *Decided in implementation, to be confirmed* (D-10066-5).
