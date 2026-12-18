# Amended 2026-12-18: what a fetch keeps is held to what was offered

*Follows 2026-12-17's "a fetch back has a base from the first".*

A fetch from a pool tells the runner what this desktop already has, the offer, and the runner
leaves that out of its bundle. What the desktop keeps of the answer is now held to the same
offer, so a fetch keeps only what the runner carried and what it was told, and a pool forgotten
is offered none of it again.

Rules 1 to 3 hold on every fetch of a pool's code, from a pool the workspace runs on as from one
it left.

1. **A bundle's prerequisites are each a commit the offer reaches.** A bundle cut against a
   commit the offer does not reach, or against a tree, a blob or a tag rather than a commit, is
   refused whole, in the same words whether or not this machine holds it.
2. **Everything else its branches need comes in the bundle.** Before that bundle reaches the
   clone, git takes it into a repository apart that holds its prerequisites' commits and their
   files, with no history, and nothing else of this machine (`git fetch --depth=1` from the
   clone). A bundle whose branches need an object it does not carry, whose pack is thin against
   one the prerequisites do not hold, or whose header names a branch at a commit it does not
   carry, is refused there by git's own checks, and nothing is fetched. purlis reads nothing of
   the pack itself. Only then is the bundle fetched into the clone, as before.
3. **A branch the bundle did not carry is a commit the offer reaches.** A branch the runner names
   at a commit its bundle did not carry, and that is not itself a commit the offer reaches (a tag
   of one is not), refuses the whole fetch, before anything is kept under
   `refs/remotes/<pool>/` or recorded as fetched, in the same words whether or not this machine
   holds that commit. A runner that has nothing new sends no bundle, and its branches are kept
   where the offer reaches them.
4. **A pool forgotten offers nothing again, and loses nothing.** As a pool is removed or
   forgotten, in each project open then, its notes, its marks, its runner's turns and the
   branches that came back from it go, in one git transaction. A branch whose commit neither a
   local branch nor an earlier forget of the name reaches is kept under
   `refs/purlis/left/<pool>/<forget>/<branch>` (docs/plane-format.md), which no fetch offers, and
   Changes lists it as from a pool forgotten. A pool added again under the name is offered none
   of it. Where the clone has a remote of the pool's name, its branches are the remote's and
   stay.
