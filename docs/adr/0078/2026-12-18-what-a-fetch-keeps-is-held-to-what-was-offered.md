# Amended 2026-12-18: what a fetch keeps is held to what was offered

*Follows 2026-12-17's "a fetch back has a base from the first".*

A fetch from a pool tells the runner what this desktop already has, the offer, and the runner
leaves that out of its bundle. What the desktop keeps of the answer is now held to the same
offer, so a fetch keeps only what the runner carried and what it was told, and a pool forgotten
is offered none of it again.

1. **A bundle's prerequisites are each reached from the offer.** A bundle from a pool the
   workspace does not run on, cut against a commit the offer does not reach, is refused whole, in
   the same words whether or not this machine holds that commit.
2. **Everything else its branches need comes in the bundle.** Before that bundle reaches the
   clone, git takes it into a repository apart that holds its prerequisites' commits and their
   files, with no history, and nothing else of this machine (`git fetch --depth=1` from the
   clone). A bundle whose branches need an object it does not carry, or whose pack is thin against
   one the prerequisites do not hold, is refused there by git's own checks, and nothing is
   fetched. purlis reads nothing of the pack itself. Only then is the bundle fetched into the
   clone, as before.
3. **A branch the bundle did not carry is reached from the offer, on every fetch.** On a pool the
   workspace runs on as on one it left, a branch the runner names at a commit its bundle did not
   carry and the offer does not reach refuses the whole fetch, before anything is kept under
   `refs/remotes/<pool>/` or recorded as fetched, in the same words whether or not this machine
   holds that commit. A runner that has nothing new sends no bundle, and its branches are kept
   where the offer reaches them.
4. **A pool forgotten offers nothing again, and loses nothing.** As a pool is removed or
   forgotten, in each project open then, its notes, its marks and the branches that came back
   from it go, in one git transaction. A branch whose commit no local branch reaches is kept
   under `refs/purlis/left/<pool>/<forget>/<branch>` (docs/plane-format.md), which no fetch
   offers, and Changes lists it as from a pool forgotten. A pool added again under the name is
   offered none of it. Where the clone has a remote of the pool's name, its branches are the
   remote's and stay.
